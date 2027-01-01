//! Where avatars first appear: flat land at a temperate latitude (G1.3i).

use creeer_math::det;
use creeer_math::glam::DVec3;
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
pub(super) fn flat(terrain: &Terrain, up: DVec3) -> bool {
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
    /// Staging only (play scenes/tests, GS-9): the tree materialises as its rooted
    /// compound and real wedge cuts are played into its stem piece in steps — the
    /// removed wood lies as chips, mass conserved, exactly as blows leave it.
    pub fn notch_tree(&mut self, tree: u64, z: f64, azimuth: f64) -> bool {
        let Some(root) = self.ensure_rooted(tree) else {
            return false;
        };
        let Some((standing, grown)) = self.standing(tree) else {
            return false;
        };
        let Some(forest) = self.trees.forest.clone() else {
            return false;
        };
        let species = &forest.species[usize::from(standing.species)];
        let leaned = creeer_sim::trees::spine::leaned_stem_turn(
            standing.turn,
            standing.seed,
            species.form.trunk_curve,
        );
        let Some((porigin, pturn)) = self.piece_world_pose(root) else {
            return false;
        };
        let r_surf = grown.surface_radius(z);
        let from = DVec3::new(det::cos(azimuth), det::sin(azimuth), 0.0);
        let stem_pt = grown.centreline_at(z) + from * r_surf;
        let point = pturn.conjugate() * ((standing.base + leaned * stem_pt) - porigin);
        let edge = DVec3::Z.cross(from).normalize_or(DVec3::Y);
        let mut solid = self.solids.bodies[&root].clone();
        let mut removed = 0.0;
        let mut depth = 0.0;
        while depth < r_surf {
            depth = (depth + r_surf * 0.1).min(r_surf);
            let out = solid.apply(creeer_sim::solid::SolidCut::Wedge {
                point,
                into: -from,
                edge,
                depth,
                // The legacy notch opening, pinned for staging (a played
                // notch's own angle is read from its cells at the fall).
                half_angle: std::f64::consts::FRAC_PI_4 * 0.5,
                half_width: (r_surf * 1.5).max(0.20),
                surface: creeer_sim::solid::FaceSurface::CutWood,
            });
            removed += out.removed_volume;
            if !out.changed {
                break;
            }
        }
        if removed > 0.0 {
            self.lay_wood_chips(
                &species.wood.clone(),
                grown.density,
                removed * grown.density,
                standing.base + leaned * stem_pt,
            );
        }
        self.replace_stem_piece(root, solid);
        self.trees.rooted_cut.insert(tree, z);
        self.tree_changed(tree);
        true
    }

    /// Whether tree `tree` was down, and the down trees' parts that are bodies.
    pub fn down(&self, tree: u64) -> bool {
        self.trees.down.contains_key(&tree)
    }

    /// The stem entities of down trees (born solids; fragments keep the tag).
    /// A down tree's stump keeps its rooted root's tag too, but it is not a
    /// part (it never fell): only the falling stem and its fragments count.
    pub fn tree_parts(&self) -> Vec<creeer_net::entity::EntityId> {
        self.solids
            .stems
            .iter()
            .filter(|(id, tree)| {
                self.trees.down.contains_key(tree) && self.trees.rooted.get(tree) != Some(id)
            })
            .map(|(id, _)| *id)
            .collect()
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
    /// Whether down part `id` still hangs on its hinge.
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
