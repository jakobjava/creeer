//! Where avatars first appear: flat land at a temperate latitude (G1.3i).

use creeer_math::det;
use creeer_math::glam::DVec3;
use creeer_sim::solid::{STEM_GEN, STEM_SIDES, SolidBase, SolidBody};
use creeer_terrain::Terrain;

/// A point on the ground of `terrain`: on land between 300 and 1500 m, at a temperate latitude
/// (30-45°, the planet turning about +Y), where the noon sun stands 45-60° high at the equinox;
/// the first such of a spread of directions, so always the same one. (Until G1.3i the first
/// land of the spread, by the pole, where the sun never rose above 4°.)
pub fn spawn_point(terrain: &Terrain) -> DVec3 {
    let (low, high) = (det::sin(30f64.to_radians()), det::sin(45f64.to_radians()));
    let up = creeer_terrain::elevation::fibonacci_sphere(5000)
        .filter(|d| (low..=high).contains(&d.y.abs()))
        .filter(|&d| (300.0..1500.0).contains(&terrain.surface_height(d)))
        .find(|&d| flat(terrain, d))
        .unwrap_or(DVec3::Y);
    ground_under(
        terrain,
        up * (terrain.planet().radius + terrain.surface_height(up) + 50.0),
    )
}

/// Whether the ground about `up` is flat enough to build on: rising or falling at most 1.5° in
/// every direction out to 5 m, 15 m and 40 m.
fn flat(terrain: &Terrain, up: DVec3) -> bool {
    let radius = terrain.planet().radius;
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let here = terrain.surface_height(up);
    let limit = det::tan(1.5f64.to_radians());
    (0..8).all(|k| {
        let (s, c) = det::sin_cos(f64::from(k) * std::f64::consts::FRAC_PI_4);
        [5.0, 15.0, 40.0].iter().all(|&d| {
            let p = (up * radius + (east * c + north * s) * d).normalize();
            (terrain.surface_height(p) - here).abs() <= limit * d
        })
    })
}

/// The point of the ground of `terrain` under (or over) `p`, along the vertical.
pub(super) fn ground_under(terrain: &Terrain, mut p: DVec3) -> DVec3 {
    let up = p.normalize();
    // The density is the height above the ground: down by it until on it.
    for _ in 0..30 {
        let d = terrain.density(p);
        p -= up * d;
        if d.abs() < 1e-4 {
            break;
        }
    }
    p
}

/// Staging for play scenes and tests (G1.10): what a scene sets up before its players come.
impl super::ServerWorld {
    /// Avatars appear at `at` from now on (a scene played elsewhere than the spawn).
    pub fn set_spawn(&mut self, at: DVec3) {
        self.spawn = at;
    }

    /// Standing tree `tree` notched at `z` m up its stem on its side `azimuth` (rad, in its own
    /// frame) to its axis, as blows would have notched it; false if it does not stand.
    pub fn notch_tree(&mut self, tree: u64, z: f64, azimuth: f64) -> bool {
        let Some((standing, grown)) = self.standing(tree) else {
            return false;
        };
        let wood = self
            .trees
            .forest
            .as_ref()
            .map(|f| f.species[usize::from(standing.species)].wood.clone())
            .unwrap_or_else(|| "spruce_green".into());
        let r = grown.radius(z);
        let cut = (self.trees.cuts.entry(tree)).or_insert_with(|| creeer_sim::trees::Cut::at(z));
        while cut.notches(r).iter().all(|n| n.depth < r) {
            cut.chop(azimuth, 1e-4 * r * r);
        }
        let cut_snap = cut.clone();
        let solid = standing_stem_solid(&grown, &wood, z, Some(&cut_snap));
        self.solids.standing.insert(tree, solid);
        self.trees.log.push(tree);
        true
    }

    /// Whether tree `tree` was felled, and the felled trees' parts that are bodies.
    pub fn felled(&self, tree: u64) -> bool {
        self.trees.felled.contains_key(&tree)
    }

    /// The stem entities of felled trees (born solids; fragments keep the tag).
    pub fn tree_parts(&self) -> Vec<creeer_net::entity::EntityId> {
        self.solids.stems.keys().copied().collect()
    }

    /// `volume` m³ dug at `at` and not yet cut (as a while of digging there leaves it).
    pub fn owe_dug(&mut self, at: DVec3, volume: f64) {
        let pit = super::digging::Pit::new(at, volume);
        self.digging.pits.insert(super::digging::spot(at), pit);
    }

    /// What was cut from the terrain by digging so far (m³).
    pub fn cut_dug(&self) -> f64 {
        self.digging.cut
    }
}

#[cfg(test)]
impl super::ServerWorld {
    /// Whether felled part `id` still hangs on its hinge.
    pub fn hinged_part(&self, id: creeer_net::entity::EntityId) -> bool {
        self.trees.hinged.contains(&id)
    }
}

impl super::ServerWorld {
    /// Lifts body `index` along the vertical until no part of it is in the ground or in
    /// another body (one put on a slope, or where a crate stands, would be in it, and be
    /// thrown out of it), with a centimetre to spare.
    pub(super) fn lift_clear(&mut self, index: usize) {
        let up = self.world.bodies[index].structure.position[0].normalize();
        for _ in 0..20 {
            let lift = self
                .world
                .touching(index, 0.0)
                .iter()
                .map(|t| (0.01 - t.gap) / t.normal.dot(up).max(0.2))
                .fold(0.0, f64::max);
            if lift <= 0.0 {
                break;
            }
            let body = &mut self.world.bodies[index];
            for p in &mut body.structure.position {
                *p += up * lift;
            }
            body.solver.reset_history(&body.structure);
        }
    }
}

/// Builds the lower curved-stem [`SolidBody`] for a standing tree, replaying any pre-existing
/// notches from `existing` (e.g. `notch_tree`) so the 3D geometry matches: the grown
/// skeleton's rings and pith axis (see the body). Save restore of carved stems comes from
/// their saved specs; only pre-v18 migration replays the legacy summary (`save/solids.rs`).
pub(super) fn standing_stem_solid(
    grown: &creeer_sim::trees::Tree,
    wood: &str,
    cut_z: f64,
    existing: Option<&creeer_sim::trees::Cut>,
) -> SolidBody {
    let cut_top = creeer_sim::trees::chop::struck_stem_top(cut_z, grown.height);
    // The skeleton's own centreline and mean surface radii (bow, gnarl, root flare): the
    // promoted stem is the drawn trunk, cut by the notch — the first strike changes nothing
    // visible but the notch (LAWS law 4, deviation tested in creeer_sim::trees::tests).
    // (The save migration in `save/solids.rs` keeps its own pinned legacy replay for
    // pre-v18 saves; runtime stems are the grown skeleton's, pith axis included.)
    // From the skeleton's first ring, below ground, as the drawn trunk starts there
    // (its nodes are buried): a foot at z = 0 put the end cap on the surface, where
    // on a slope its downhill half showed at the tree's foot (2026-12-11). The cap
    // then sits under terrain like the uncut mesh's buried foot.
    let from = grown.stem_rings.first().map_or(0.0, |r| r.centre.z);
    let rings = grown.stem_solid_rings(from, cut_top, DVec3::ZERO);
    let pith = grown.stem_pith_points(from, cut_top, DVec3::ZERO);
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings,
            sides: STEM_SIDES,
            bark: true,
            r#gen: STEM_GEN,
        },
        wood.to_string(),
        grown.density,
        Some(DVec3::Z),
    );
    solid.pith = pith;
    if let Some(cut) = existing {
        let r = grown.radius(cut.z);
        for notch in cut.notches(r) {
            if notch.depth <= 1e-4 {
                continue;
            }
            let from = DVec3::new(det::cos(notch.azimuth), det::sin(notch.azimuth), 0.0);
            // The wedge starts at the true (centreline, surface-radius) surface: replayed
            // depth is the played gained depth, bottom for bottom.
            let point = grown.centreline_at(cut.z) + from * grown.surface_radius(cut.z);
            let edge = DVec3::Z.cross(from).normalize_or(DVec3::Y);
            let half_angle = (0.5 * creeer_sim::trees::chop::OPENING).clamp(0.15, 0.6);
            solid.apply(creeer_sim::solid::SolidCut::Wedge {
                point,
                into: -from,
                edge,
                depth: notch.depth,
                half_angle,
                half_width: (r * 1.5).max(0.20),
                surface: creeer_sim::solid::FaceSurface::CutWood,
            });
        }
    }
    solid
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The promoted stem starts at the skeleton's first (buried) ring, as the
    /// drawn trunk does (its nodes begin below ground): starting at z = 0 put
    /// the foot's end cap on the surface, where on a slope its downhill half
    /// showed as a cut-wood disc at the tree's foot (2026-12-11).
    #[test]
    fn the_standing_stem_solid_starts_below_ground() {
        let species =
            creeer_sim::trees::species::load(&creeer_data::Data::base()).expect("species");
        let sp = &species[0];
        let tree = creeer_sim::trees::Tree::grow(sp, 7, 0.3);
        let first = tree.stem_rings.first().expect("stem rings").centre;
        assert!(first.z < 0.0, "skeleton buries its first ring: {}", first.z);
        let solid = standing_stem_solid(&tree, &sp.wood, 0.7, None);
        let min_z = solid
            .cells()
            .iter()
            .flat_map(|c| c.vertices.iter().map(|v| v.z))
            .fold(f64::INFINITY, f64::min);
        assert!(
            min_z < -0.2,
            "the solid's foot is buried below ground: min z {min_z}"
        );
        assert!(
            (min_z - first.z).abs() < 1e-9,
            "foot on the first ring: {min_z} vs {}",
            first.z
        );
    }
}
