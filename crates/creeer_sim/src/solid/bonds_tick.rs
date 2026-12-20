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
use super::section::slice_section_of;
use super::{Bond, ConvexCell, CrossSection, SolidBody};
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
        self.structural_severances_stations(law, axis, &|_s| (weight_n, load_at))
    }

    /// Same sweep as [`structural_severances`] with the load priced per
    /// station: `loads(s)` is the `(weight_n, load_at)` pair of everything
    /// above the station plane at `s` (m along `axis`), so a column's own
    /// weight prices its lower sections fully and its crown hardly at all
    /// (ADR-0071 D3 stem stations). The mechanism — stations, plastic
    /// block, tension-side-first order, split-moment stop — is unchanged.
    pub fn structural_severances_stations(
        &self,
        law: &MatterLaw,
        axis: DVec3,
        loads: &dyn Fn(f64) -> (f64, DVec3),
    ) -> Vec<Severance> {
        let axis = axis.normalize_or_zero();
        if axis == DVec3::ZERO {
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
        // Per-cell axial coordinates, computed once: centroid stations
        // below read `cent_ax` (the same dot products `crosses` made per
        // bond per station), and the section slicer is handed only the
        // cells whose AABB range straddles the station plane (a cell
        // outside that range slices to nothing, so the section — sums
        // and all — is identical).
        let cent_ax: Vec<f64> = cells.iter().map(|c| c.centroid.dot(axis)).collect();
        let box_ax: Vec<(f64, f64)> = cells.iter().map(|c| axial_box(c.bounds, axis)).collect();
        let stations = stations(&intact, axis);
        let mut severed: Vec<(u16, u16)> = Vec::new();
        let mut out: Vec<Severance> = Vec::new();
        for s in stations {
            // Crossing bonds: cell pairs straddling the station plane.
            let crossing: Vec<&Bond> = intact
                .iter()
                .filter(|b| {
                    let key = cell_key(b);
                    if severed.contains(&key) {
                        return false;
                    }
                    crosses_ax(cent_ax[usize::from(key.0)], cent_ax[usize::from(key.1)], s)
                })
                .copied()
                .collect();
            if crossing.is_empty() {
                continue;
            }
            let plane_p = axis * s;
            let straddling: Vec<&ConvexCell> = cells
                .iter()
                .enumerate()
                .filter(|&(i, _)| {
                    let (alo, ahi) = box_ax[i];
                    alo - s <= 1e-9 && ahi - s > 1e-9
                })
                .map(|(_, c)| c)
                .collect();
            let Some(sec) = slice_section_of(straddling.into_iter(), plane_p, axis) else {
                continue;
            };
            let (weight_n, load_at) = loads(s);
            if !weight_n.is_finite() || weight_n <= 0.0 {
                continue;
            }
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
/// lies in it and bridges nothing across it. `ca`/`cb` are the cells'
/// centroid coordinates along `axis` (the same dots, precomputed).
fn crosses_ax(ca: f64, cb: f64, s: f64) -> bool {
    const EPS: f64 = 1e-6;
    let (ca, cb) = (ca - s, cb - s);
    let (lo, hi) = (ca.min(cb), ca.max(cb));
    lo <= EPS && hi >= -EPS && hi - lo > EPS
}

/// `(min, max)` of `axis · x` over an AABB (m): the exact box range
/// (componentwise extrema), a proven superset of the range over any
/// points inside the box — so a cell whose box range misses a station
/// plane (beyond the slicer's own 1e-9 m seam tolerance) cannot be
/// sliced by it and contributes no polygon there.
fn axial_box(bounds: (DVec3, DVec3), axis: DVec3) -> (f64, f64) {
    let (lo, hi) = bounds;
    let at_lo = |a: f64, l: f64, h: f64| if a >= 0.0 { a * l } else { a * h };
    let at_hi = |a: f64, l: f64, h: f64| if a >= 0.0 { a * h } else { a * l };
    (
        at_lo(axis.x, lo.x, hi.x) + at_lo(axis.y, lo.y, hi.y) + at_lo(axis.z, lo.z, hi.z),
        at_hi(axis.x, lo.x, hi.x) + at_hi(axis.y, lo.y, hi.y) + at_hi(axis.z, lo.z, hi.z),
    )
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
