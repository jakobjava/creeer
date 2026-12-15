//! A felled tree's parts (`docs/adr/0031-trees.md`, decision 6): a span of its stem with the
//! branches still on it, as a rigid body: its mass, its centre and inertia (its crown's mass
//! where it hangs), and its stem's hull. Branches are cut off a node thinnest first, so a part
//! only counts how many are gone at each node. And a standing tree's trunk as the round
//! segments a character walks into.

use super::grow::{Node, Tree, combine};
use super::species::Species;
use crate::solid::{STEM_GEN, STEM_SIDES, SolidBase, SolidBody, StemRing};
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_physics::world::shape::StaticShape;

/// The thinnest a hull's ring is drawn to (m): a stem's top is a point.
const TIP: f64 = 0.01;
/// A standing trunk's collision segments: round cylinders on the skeleton centreline
/// (below), not boxes: the drawn trunk is round (its mesh twelve-sided at best LOD, law 4),
/// and a square box of its area stands 11% of a radius proud at its faces and 25% at its
/// corners — a pole leaned on it slid on corners the player never saw, and rolled on the
/// facets of a prism trunk. Each segment is sized so its radius tapers by at most 4 mm
/// along it (deviation from `surface_radius(z)` on `centreline_at(z)` at most ~2 mm, at
/// its mid radius) and its centreline chord sags at most ~1.4 mm: within 4 mm everywhere
/// (stated tolerance, law 4), typically ~2 mm.
const SEGMENT_MAX: f64 = 1.0;
const SEGMENT_MIN: f64 = 0.2;
const TAPER_STEP: f64 = 0.004;
const THINNEST_SEGMENT: f64 = 0.03;

/// A pre-v24 save's record of a down tree part: the tree (to grow again), the span of its
/// stem (m from its base), and how many branches were cut off each node (thinnest first;
/// none listed: none). Migration-only since GS-8 (ADR-0071 addendum): no runtime path
/// constructs one — a fall births its compound from the span enumeration
/// [`Tree::branches_between`] and the compound's own node bonds, and only loading an old
/// save reads this record (and honours its off-counts, so branches already off in that
/// save's day are not resurrected). GS-11 deletes it with the save bump.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub species: u16,
    pub seed: u64,
    pub dbh: f64,
    pub from: f64,
    pub to: f64,
    pub cut: Vec<u8>,
}

impl Part {
    /// How many branches are off node `k`.
    pub fn off(&self, k: usize) -> usize {
        usize::from(self.cut.get(k).copied().unwrap_or(0))
    }
}

impl Tree {
    /// Node `node`'s branches, thinnest first: the order they are cut off in.
    pub fn cut_order(node: &Node) -> Vec<usize> {
        let mut order: Vec<usize> = (0..node.branches.len()).collect();
        order.sort_by(|a, b| {
            node.branches[*a]
                .radius
                .total_cmp(&node.branches[*b].radius)
        });
        order
    }

    /// Every branch of every node whose height is in `[from, to)` (m up the stem):
    /// (node, branch) indices in record order. This is the runtime enumeration a fall
    /// births a compound from (GS-8): what is still attached afterwards is the
    /// compound's node bonds, never a count kept here.
    pub fn branches_between(&self, from: f64, to: f64) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (k, node) in self.nodes.iter().enumerate() {
            if node.z < from || node.z >= to {
                continue;
            }
            out.extend((0..node.branches.len()).map(|b| (k, b)));
        }
        out
    }

    /// The branches still on a saved legacy `part`: (node, branch) indices, its
    /// span and its thinnest-first off-counts honoured. Migration-only (GS-8):
    /// loading a pre-v24 save is its only caller; GS-11 deletes it with `Part`.
    pub fn kept(&self, part: &Part) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (k, node) in self.nodes.iter().enumerate() {
            if node.z < part.from || node.z >= part.to {
                continue;
            }
            for &b in Self::cut_order(node).iter().skip(part.off(k)) {
                out.push((k, b));
            }
        }
        out
    }

    /// A saved legacy `part`'s mass (kg), its centre (tree frame) and inertia about
    /// it: the analytic lumps load migration places the born compound by (its saved
    /// pose was of these lumps). Migration-only since GS-8 (its analytic-oracle test
    /// in `tests_cut.rs` stays as the migration centre's pin); GS-11 deletes it.
    pub fn part_mass(&self, part: &Part) -> (f64, DVec3, DMat3) {
        let mut lumps = vec![self.stem(part.from, part.to)];
        for (k, b) in self.kept(part) {
            let node = &self.nodes[k];
            lumps.push(self.branch(node, &node.branches[b]));
        }
        combine(&lumps)
    }

    /// This stem from `from` to `to` (m, `to` at most the tree's height) as a born
    /// [`SolidBody`] (the fall's stem and the extension above a severed standing
    /// solid): rings on the drawn centreline at the drawn surface radii, at most
    /// 0.6 m apart (the ends, every skeleton ring height inside, and a 0.6 m grid),
    /// in the tree frame. Its mass is those frustums' area-exact sum — the shape
    /// that is drawn is the shape that falls (LAWS 4); it differs from the analytic
    /// `stem_exact` integral by the skeleton's own radius measure, root collar
    /// included (per-species measured bands in `down_tests.rs`, ADR-0071 addendum:
    /// above the flare zone 0.97–1.01×, full spans to 1.21× for oak).
    pub fn stem_solid(&self, from: f64, to: f64, material: &str) -> SolidBody {
        let mut zs: Vec<f64> = vec![from, to];
        let mut z = from + 0.6;
        while z < to {
            zs.push(z);
            z += 0.6;
        }
        for r in &self.stem_rings {
            if r.centre.z > from && r.centre.z < to {
                zs.push(r.centre.z);
            }
        }
        zs.sort_by(f64::total_cmp);
        zs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let rings: Vec<StemRing> = zs
            .iter()
            .map(|&z| StemRing {
                center: self.centreline_at(z),
                radius: self.surface_radius(z).max(0.008),
            })
            .collect();
        let mut solid = SolidBody::from_base(
            SolidBase::CurvedStem {
                rings,
                sides: STEM_SIDES,
                bark: true,
                r#gen: STEM_GEN,
            },
            material.to_string(),
            self.density,
            Some(DVec3::Z),
        );
        solid.pith = self.pith_points_at(&zs, DVec3::ZERO);
        solid
    }

    /// Node `k`'s branch `b` as a born [`SolidBody`]: the drawn skeleton tube of that
    /// branch (its curved nodes, scaled as the tree is), turned into a branch-local
    /// frame (+z along its base-to-tip chord, origin at its base), with every ring
    /// radius scaled by one factor so the frustum volume times the wood density is
    /// exactly the branch's allocated fresh wood (`branch.wood`). The drawn taper
    /// ratios and arc length survive the solve unchanged; the radius factor itself is
    /// measured per species in `down_tests.rs` (ADR-0071 addendum: 0.64–1.81 across
    /// the shipped species — the archetype tube radii and the allometric allocation
    /// disagree in the data, and mass is the measured quantity).
    ///
    /// Returns the solid, the branch base in the tree frame (the tube's first scaled
    /// node), the local-to-tree turn, and the solved base radius (m).
    pub fn branch_solid(
        &self,
        species: &Species,
        k: usize,
        b: usize,
        material: &str,
    ) -> Option<(SolidBody, DVec3, DQuat, f64)> {
        let node = self.nodes.get(k)?;
        let branch = node.branches.get(b)?;
        if branch.wood <= 0.0 || self.density <= 0.0 {
            return None;
        }
        let skel = self.skeleton.as_ref()?;
        let (r_scale, h_scale) = super::skeleton::instance_scale(species, skel, self.dbh);
        let scale_pt = |p: DVec3| DVec3::new(p.x * r_scale, p.y * r_scale, p.z * h_scale);
        let flat: usize = self.nodes[..k]
            .iter()
            .map(|n| n.branches.len())
            .sum::<usize>()
            + b;
        let tube = skel.branches.iter().filter(|t| t.order == 2).nth(flat);
        let (points, radii): (Vec<DVec3>, Vec<f64>) = match tube {
            Some(tube) if tube.nodes.len() >= 2 => (
                tube.nodes.iter().map(|n| scale_pt(n.pos)).collect(),
                tube.nodes.iter().map(|n| n.radius * r_scale).collect(),
            ),
            _ => {
                // No skeleton tube for this record: the straight chord the crown draw
                // falls back to, base radius tapering to a fifth at the tip.
                let base = self.centreline_at(node.z);
                (
                    vec![base, base + branch.direction() * branch.length],
                    vec![branch.radius.max(0.012), (0.22 * branch.radius).max(0.005)],
                )
            }
        };
        let base = points[0];
        let axis = (points[points.len() - 1] - base).normalize_or(DVec3::Z);
        let reference = if axis.z.abs() < 0.9 {
            DVec3::Z
        } else {
            DVec3::X
        };
        let x = (reference - axis * reference.dot(axis)).normalize_or(DVec3::X);
        let y = axis.cross(x);
        let turn = DQuat::from_mat3(&DMat3::from_cols(x, y, axis)).normalize();
        // Rings rising along the local axis (a droop may fold a node back; it drops).
        let mut centres: Vec<DVec3> = Vec::with_capacity(points.len());
        let mut radii_kept: Vec<f64> = Vec::with_capacity(points.len());
        for (p, r) in points.iter().zip(&radii) {
            let local = turn.conjugate() * (*p - base);
            if centres
                .last()
                .is_some_and(|c: &DVec3| local.z <= c.z + 1e-9)
            {
                continue;
            }
            centres.push(local);
            radii_kept.push(*r);
        }
        if centres.len() < 2 {
            return None;
        }
        // The last drawn point always closes the tube.
        let last = turn.conjugate() * (*points.last().expect("points") - base);
        if last.z > centres.last().expect("centres").z + 1e-9 {
            centres.push(last);
            radii_kept.push(*radii.last().expect("radii"));
        }
        let drawn_vol: f64 = centres
            .windows(2)
            .zip(radii_kept.windows(2))
            .map(|(w, r)| {
                let h = w[1].z - w[0].z;
                std::f64::consts::PI * h * (r[0] * r[0] + r[0] * r[1] + r[1] * r[1]) / 3.0
            })
            .sum();
        if drawn_vol <= 0.0 || !drawn_vol.is_finite() {
            return None;
        }
        let solve = ((branch.wood / self.density) / drawn_vol).sqrt();
        let rings: Vec<StemRing> = centres
            .iter()
            .zip(&radii_kept)
            .map(|(&center, &r)| StemRing {
                center,
                radius: (r * solve).max(1e-6),
            })
            .collect();
        let base_radius = rings[0].radius;
        let solid = SolidBody::from_base(
            SolidBase::CurvedStem {
                rings,
                sides: STEM_SIDES,
                bark: true,
                r#gen: STEM_GEN,
            },
            material.to_string(),
            self.density,
            Some(DVec3::Z),
        );
        Some((solid, base, turn, base_radius))
    }

    /// The round segments a standing trunk is to what walks into it, up to height `up_to`
    /// (m): cylinders on the skeleton centreline the render draws (`centreline_at`, in the
    /// tree frame `turn` puts at `base`: bow, crookedness and flare included, at the mean
    /// fluted `surface_radius`), each sized by the tolerance above. This rebases the
    /// failing-tests cylinders (which followed the old sinusoidal `bow_max` spine of the
    /// pre-skeleton tree) onto the one skeleton g3 now grows: same round shape and 4 mm
    /// tolerance, measured against `surface_radius(z)` on `centreline_at(z)` instead of
    /// the analytic `radius(z)` on a sine bow. A segment is shortened (down to
    /// `SEGMENT_MIN`) while the centreline chord's mid sagitta exceeds ~1.4 mm or the
    /// surface radius changes by more than `TAPER_STEP` along it, so the stated tolerance
    /// holds whatever the skeleton's local crookedness.
    pub fn trunk_collision(&self, base: DVec3, turn: DQuat, up_to: f64) -> Vec<StaticShape> {
        let mut out = Vec::new();
        let top = up_to.min(self.height);
        let on = |z: f64| base + turn * self.centreline_at(z);
        let mut z = 0.0;
        while z < top {
            let r_here = self.surface_radius(z);
            if r_here < THINNEST_SEGMENT {
                break;
            }
            let mut step = SEGMENT_MAX.min(top - z);
            loop {
                let next = z + step;
                let sagitta = (on(0.5 * (z + next)) - 0.5 * (on(z) + on(next))).length();
                let taper = (self.surface_radius(next) - r_here).abs();
                if step <= SEGMENT_MIN || (sagitta <= 0.0014 && taper <= TAPER_STEP) {
                    break;
                }
                step = (0.5 * step).max(SEGMENT_MIN).min(top - z);
            }
            let next = (z + step).min(top);
            let (a, b) = (on(z), on(next));
            let axis = b - a;
            let length = axis.length();
            if length <= 1e-12 {
                break;
            }
            out.push(StaticShape::Cylinder {
                center: 0.5 * (a + b),
                rotation: DQuat::from_rotation_arc(DVec3::Z, axis / length),
                radius: self.surface_radius(0.5 * (z + next)).max(TIP),
                length,
            });
            z = next;
        }
        out
    }
}
