//! The structural tick (ARCHITECTURE §2 step 5, ADR-0059): a pure function
//! of a solid, its law, and the current loads in body-local coordinates.
//! Sections are sliced along the grain axis at each bond-row station and
//! priced by the ADR-0047 plastic block; a section at utilisation ≥ 1
//! severs its crossing bonds tension-side first, in a fixed id-sorted
//! order, stopping as soon as the bond graph splits. The caller converts
//! own weight (through lean/bow), wind (into the stem frame) and carried
//! or bonded loads into `(weight_n, load_at)` body-local — this fn never
//! sees a world frame, so the ADR-0047 frame bug cannot recur here.

use super::bonds::cell_groups;
use super::{Bond, CrossSection, SolidBody};
use creeer_materials::MatterLaw;
use creeer_math::glam::{DVec2, DVec3};

/// One bond severed by [`SolidBody::structural_severances`], with the
/// failing section's hinge: pivot point and fall way, body-local (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Severance {
    /// The severed cell pair, sorted.
    pub bond: (u16, u16),
    /// `(hinge point, fall direction)` of the section that let go.
    pub hinge: (DVec3, DVec3),
}

impl SolidBody {
    /// Bonds this load severs, in severance order (empty when the solid
    /// carries the load, is already split, `weight_n` is not positive, or
    /// severing every failing ring still leaves the graph in one piece —
    /// such marks are discarded, never returned: a caller applying them
    /// and committing one piece would keep server-side damage the spec
    /// drops, diverging from a resynced client's derived bonds).
    ///
    /// `weight_n` (N) is the axial compressive resultant along `axis`
    /// (unit grain direction, body-local); `load_at` (m, body-local) is any
    /// point on its line of action. Stations ascend along `axis`; within a
    /// failing ring, bonds sever by descending tensile traction over their
    /// scattered `t_peak`, then by bond id. Applying each `bond` as a
    /// `SolidCut::Sever` and committing splits the solid at that ring.
    pub fn structural_severances(
        &self,
        law: &MatterLaw,
        weight_n: f64,
        load_at: DVec3,
        axis: DVec3,
    ) -> Vec<Severance> {
        let axis = axis.normalize_or_zero();
        if axis == DVec3::ZERO || !weight_n.is_finite() || weight_n <= 0.0 {
            return Vec::new();
        }
        let cells = self.cells();
        let n = cells.len();
        if n < 2 {
            return Vec::new();
        }
        let bonds = self.bonds(law);
        if cell_groups(n, &bonds, &[]).len() != 1 {
            return Vec::new();
        }
        let intact: Vec<&Bond> = bonds.iter().filter(|b| b.damage < 1.0).collect();
        let stations = stations(&intact, axis);
        let mut severed: Vec<(u16, u16)> = Vec::new();
        let mut out: Vec<Severance> = Vec::new();
        for s in stations {
            // Crossing bonds: cell pairs straddling the station plane.
            let crossing: Vec<&Bond> = intact
                .iter()
                .filter(|b| {
                    let key = cell_key(b);
                    !severed.contains(&key) && crosses(&cells, b, axis, s)
                })
                .copied()
                .collect();
            if crossing.is_empty() {
                continue;
            }
            let plane_p = axis * s;
            let Some(sec) = self.slice_section(plane_p, axis) else {
                continue;
            };
            let load2 = project(load_at, &sec);
            if sec.utilisation(weight_n, load2, law.f_m_par, law.f_c_par) < 1.0 {
                continue;
            }
            let (hp, hw) = sec.hinge(load2);
            let hinge = (
                sec.origin + sec.u * hp.x + sec.v * hp.y,
                sec.u * hw.x + sec.v * hw.y,
            );
            let mut ordered = crossing;
            ordered.sort_by(|a, b| {
                tensile_ratio(&sec, load2, weight_n, a)
                    .total_cmp(&tensile_ratio(&sec, load2, weight_n, b))
                    .reverse()
                    .then_with(|| cell_key(a).cmp(&cell_key(b)))
            });
            for bond in ordered {
                let key = cell_key(bond);
                severed.push(key);
                out.push(Severance { bond: key, hinge });
                if cell_groups(n, &bonds, &severed).len() > 1 {
                    return out;
                }
            }
        }
        // Final connectivity check (blocker 3): severing every failing
        // ring's bonds can still leave the graph bridged (e.g. through
        // cells centred on a station plane). Only a splitting set is
        // returned; the rest is discarded whole.
        if cell_groups(n, &bonds, &severed).len() <= 1 {
            return Vec::new();
        }
        out
    }
}

/// Station coordinates (m along `axis`) of bond centroids, grouped within
/// the seam tolerance and ascending — one per bond row along the grain.
fn stations(bonds: &[&Bond], axis: DVec3) -> Vec<f64> {
    let mut coords: Vec<f64> = bonds.iter().map(|b| b.centroid.dot(axis)).collect();
    coords.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::new();
    for c in coords {
        if out.last().is_none_or(|&s| (c - s).abs() > 1e-6) {
            out.push(c);
        }
    }
    out
}

/// The sorted cellpair of a cell–cell bond.
fn cell_key(b: &Bond) -> (u16, u16) {
    let (super::BondEnd::Cell(x), super::BondEnd::Cell(y)) = (b.a, b.b) else {
        return (0, 0);
    };
    (x.min(y), x.max(y))
}

/// Whether the bond bridges the station plane `axis·x = s`: its cells'
/// centroids lie on opposite sides, or one lies on the plane within the
/// seam tolerance (a cell centred on the station bridges through it —
/// strict straddle missed those bonds, and the station float itself sits
/// an ulp off the exact plane). A bond with both centroids on the plane
/// lies in it and bridges nothing across it.
fn crosses(cells: &[super::ConvexCell], b: &Bond, axis: DVec3, s: f64) -> bool {
    const EPS: f64 = 1e-6;
    let (x, y) = cell_key(b);
    let (ca, cb) = (
        cells[usize::from(x)].centroid.dot(axis) - s,
        cells[usize::from(y)].centroid.dot(axis) - s,
    );
    let (lo, hi) = (ca.min(cb), ca.max(cb));
    lo <= EPS && hi >= -EPS && hi - lo > EPS
}

/// A body-local point in the section's `(u, v)` coordinates.
fn project(p: DVec3, sec: &CrossSection) -> DVec2 {
    let rel = p - sec.origin;
    DVec2::new(rel.dot(sec.u), rel.dot(sec.v))
}

/// Tensile demand over capacity at a bond centroid under the eccentric
/// load: the elastic tensile stress `-W/A - W·(J⁻¹e)·(q−C)` where positive
/// (tension side), over the bond's scattered `t_peak`. Ordering only — the
/// plastic block above already decided the section fails. For a degenerate
/// section (the plastic block's own fallback) the projection of the bond
/// onto the eccentricity direction orders instead, still over `t_peak`.
fn tensile_ratio(sec: &CrossSection, load2: DVec2, weight: f64, bond: &Bond) -> f64 {
    let q = project(bond.centroid, sec);
    let rel = q - sec.centroid;
    let ecc = load2 - sec.centroid;
    let det_j = sec.i_vv * sec.i_uu - sec.i_uv * sec.i_uv;
    let trace = sec.i_vv + sec.i_uu;
    let drive = if trace > 0.0 && det_j > trace * trace * 1e-12 && ecc.length_squared() > 1e-24 {
        let grad = DVec2::new(
            sec.i_uu * ecc.x - sec.i_uv * ecc.y,
            sec.i_vv * ecc.y - sec.i_uv * ecc.x,
        ) / det_j;
        (-weight / sec.area - weight * grad.dot(rel)).max(0.0)
    } else if ecc.length_squared() > 1e-24 {
        (-rel.dot(ecc.normalize())).max(0.0) * weight / sec.area.max(1e-12)
    } else {
        0.0
    };
    if bond.t_peak > 0.0 {
        drive / bond.t_peak
    } else {
        drive
    }
}
