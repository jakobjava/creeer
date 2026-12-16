//! A blow lands where the crosshair pointed (the user's play, 2026-12-11, audit
//! `aim-and-hit.md`): it cuts the aimed face of the bowed stem solid, along the player's
//! look, within the one reach law the client offers by — never re-aimed from the
//! striker's centre along the straight axis.

use super::trees_tests::{a_tree, stand, wait};
use super::*;
use creeer_net::message::Target;
use creeer_sim::trees::{Standing, Tree, spine};

/// Ada by a standing tree, the steel axe in her hands; the tree, as grown, and its frame's east/north.
fn ada_by_a_tree() -> (ServerWorld, EntityId, Standing, Tree, DVec3, DVec3) {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    super::tools_items_tests::steel_axe(&mut w, ada);
    let (t, tree) = a_tree(&w);
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    (w, ada, t, tree, east, north)
}

/// The leaned (solid) frame's turn for `t` in world `w`.
fn leaned(w: &ServerWorld, t: &Standing) -> creeer_math::glam::DQuat {
    let species = &w.forest().expect("trees").species[usize::from(t.species)];
    spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve)
}

/// One blow at the aimed point `at` on tree `t`, along Ada's look at it, as the client
/// sends it (its swing stepped out by the caller via `wait`).
fn blow(w: &mut ServerWorld, ada: EntityId, t: &Standing, at: DVec3) -> Result<(), String> {
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let centre = creeer_sim::reach::eye(centre, centre.normalize());
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::StrikeTree {
            tree: t.id,
            target: Target {
                body: None,
                at,
                seen: now,
            },
            look: (at - centre).normalize_or(DVec3::X),
            started: now,
        },
        Some(ada),
    )
}

/// The surface point at `height` on the side facing Ada now, and Ada's centre.
fn facing_point(w: &ServerWorld, ada: EntityId, t: &Standing, tree: &Tree, height: f64) -> DVec3 {
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let turn = leaned(w, t);
    let local_ada = turn.conjugate() * (centre - t.base);
    let on_axis = tree.centreline_at(height);
    let from = (local_ada - on_axis)
        .reject_from(DVec3::Z)
        .normalize_or(DVec3::X);
    t.base + turn * (on_axis + from * tree.surface_radius(height))
}

/// Ada's blow at `height` on tree `t`, as the client sends it from the crosshair: aimed
/// at the bowed surface point she faces (centreline plus surface radius toward her),
/// along her look at it.
pub(super) fn strike_tree_command(
    w: &ServerWorld,
    ada: EntityId,
    t: &Standing,
    tree: &Tree,
    height: f64,
) -> Command {
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let species = &w.forest().expect("the packs have trees").species[usize::from(t.species)];
    let leaned =
        creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
    let on_axis = tree.centreline_at(height);
    let local_ada = leaned.conjugate() * (centre - t.base);
    let from = (local_ada - on_axis)
        .reject_from(DVec3::Z)
        .normalize_or(DVec3::X);
    let at = t.base + leaned * (on_axis + from * tree.surface_radius(height));
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    Command::StrikeTree {
        tree: t.id,
        target: Target {
            body: None,
            at,
            seen: now,
        },
        look: (at - centre).normalize_or(DVec3::X),
        started: now,
    }
}

#[test]
fn a_blow_cuts_the_face_the_crosshair_pointed_at_not_the_strikers_face() {
    let (mut w, ada, t, tree, east, north) = ada_by_a_tree();
    let r = tree.radius(1.0);
    // Ada stands north-east of the trunk, where the east face is squarely in her sight;
    // the crosshair (and so the blow) is on that face, not on the face toward her centre.
    let side = (east + north).normalize_or(DVec3::X);
    stand(&mut w, ada, &t, side, r + 0.6);
    let turn = leaned(&w, &t);
    let east_local = (turn.conjugate() * east)
        .reject_from(DVec3::Z)
        .normalize_or(DVec3::X);
    let at = t.base + turn * (tree.centreline_at(1.0) + east_local * tree.surface_radius(1.0));
    blow(&mut w, ada, &t, at).expect("the blow is accepted");
    wait(&mut w, ada, 120);
    let east_local = (leaned(&w, &t).conjugate() * east)
        .reject_from(DVec3::Z)
        .normalize_or(DVec3::X);
    let aimed = creeer_math::det::atan2(east_local.y, east_local.x);
    // Played-vs-virgin radial depths at 1.0 m (flutes cancel on the same
    // ray), sampled for the groove-depth assert at the struck face below.
    let solid = w
        .solids
        .bodies[&w.rooted_of(t.id).expect("rooted")]
        .clone();
    let wood = w.forest().expect("trees").species[usize::from(t.species)]
        .wood
        .clone();
    let uncut = tree.stem_solid(0.0, tree.height, &wood);
    let depths: Vec<f64> = (0..72)
        .map(|k| {
            let az = std::f64::consts::TAU * f64::from(k) / 72.0;
            let dir = DVec3::new(creeer_math::det::cos(az), creeer_math::det::sin(az), 0.0);
            let centre_pt = tree.centreline_at(1.0);
            let origin = centre_pt + dir * (tree.surface_radius(1.0) + 0.3);
            match (
                solid.raycast(origin, -dir, 1.0),
                uncut.raycast(origin, -dir, 1.0),
            ) {
                (Some(h), Some(h0)) => {
                    (h0.point - centre_pt).dot(dir) - (h.point - centre_pt).dot(dir)
                }
                _ => 0.0,
            }
        })
        .collect();
    let deepest = depths.iter().copied().fold(0.0f64, f64::max);
    // Where the handler's cast (from behind the aimed point, along the look)
    // strikes the virgin stem: that face's azimuth, and the played depth
    // measured there. (The groove bottom/mouth rotate along the drive, so
    // neither is the struck face — the cast hit is.)
    let (azimuth, depth_at_hit) = {
        let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let eye = creeer_sim::reach::eye(centre, centre.normalize());
        let turn = leaned(&w, &t);
        let aimed_local = turn.conjugate() * (at - t.base);
        let way_local = (turn.conjugate() * (at - eye).normalize_or(DVec3::X)).normalize_or(DVec3::X);
        let facing = (aimed_local - tree.centreline_at(aimed_local.z))
            .reject_from(DVec3::Z)
            .normalize_or(DVec3::X);
        let drive = way_local
            .reject_from(DVec3::Z)
            .normalize_or(-facing);
        let origin = aimed_local - drive * 0.6;
        let hit = uncut
            .raycast(origin, drive, 2.0)
            .expect("the cast strikes the virgin stem");
        let ch = hit.point - tree.centreline_at(hit.point.z);
        let az = creeer_math::det::atan2(ch.y, ch.x);
        let step = std::f64::consts::TAU / 72.0;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = ((az / step).round() as i32).rem_euclid(72) as usize;
        (az, depths[k])
    };
    assert!(
        depth_at_hit > 0.01,
        "groove at the struck face: {depth_at_hit:.3} m deep"
    );
    assert!(deepest > 0.005, "wood came out of the stem: {deepest:.3} m groove");
    let off = (azimuth - aimed)
        .rem_euclid(std::f64::consts::TAU)
        .min(std::f64::consts::TAU - (azimuth - aimed).rem_euclid(std::f64::consts::TAU));
    assert!(
        off < 0.35,
        "notch azimuth {azimuth:.2} rad is {:.0} deg from the aimed east face {aimed:.2}",
        off.to_degrees()
    );
}

/// The birch nearest the spawn, grown (the most bowed species in the packs).
fn a_birch(w: &ServerWorld) -> (Standing, Tree) {
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let birch = forest
        .species
        .iter()
        .position(|s| s.name == "birch")
        .expect("birch in the packs");
    let spawn = w.spawn();
    let mut near: Vec<Standing> = forest
        .cells_near(spawn, 60.0)
        .into_iter()
        .flat_map(|c| forest.in_cell(&w.terrain, c))
        .filter(|t| t.species == u16::try_from(birch).unwrap() && (0.10..0.40).contains(&t.dbh))
        .collect();
    near.sort_by(|a, b| {
        (a.base - spawn)
            .length()
            .total_cmp(&(b.base - spawn).length())
    });
    let t = near[0];
    (t, forest.grow(&t))
}

#[test]
fn a_blow_on_a_bowed_birch_lands_on_the_bowed_surface() {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    super::tools_items_tests::steel_axe(&mut w, ada);
    // Among the birches near the spawn, the one whose bow stands farthest outside its
    // surface radius at a height a player can reach and bite at (1.2-2.4 m), there to
    // be aimed at side-on to the bow (her body direction perpendicular to it).
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let birch = forest
        .species
        .iter()
        .position(|s| s.name == "birch")
        .expect("birch in the packs");
    let spawn = w.spawn();
    let mut near: Vec<Standing> = forest
        .cells_near(spawn, 60.0)
        .into_iter()
        .flat_map(|c| forest.in_cell(&w.terrain, c))
        .filter(|t| t.species == u16::try_from(birch).unwrap() && (0.10..0.40).contains(&t.dbh))
        .collect();
    near.sort_by(|a, b| {
        (a.base - spawn)
            .length()
            .total_cmp(&(b.base - spawn).length())
    });
    let mut best: Option<(Standing, Tree, f64, f64)> = None;
    for cand in near.iter().take(16) {
        let grown = forest.grow(cand);
        for k in 0..=12 {
            let z = 1.2 + 0.1 * f64::from(k);
            let bow = grown.centreline_at(z).truncate().length();
            let ratio = bow / grown.surface_radius(z);
            if best.as_ref().is_none_or(|(_, _, _, br)| ratio > *br) {
                best = Some((*cand, grown.clone(), z, ratio));
            }
        }
    }
    let (z, ratio) = best.as_ref().map_or((0.0, 0.0), |(_, _, z, r)| (*z, *r));
    assert!(
        ratio > 1.15,
        "staged bow {ratio:.2} radii outside the straight axis"
    );
    let (t, tree) = best.map(|(t, g, _, _)| (t, g)).expect("a birch");
    let turn = leaned(&w, &t);
    let bow = tree.centreline_at(z).truncate();
    assert!(
        bow.length() > tree.surface_radius(z),
        "the old straight ray misses"
    );
    let side_local = DVec3::new(-bow.y, bow.x, 0.0).normalize_or(DVec3::X);
    let side = (turn * side_local).normalize_or(DVec3::X);
    stand(&mut w, ada, &t, side, tree.surface_radius(z) + 0.6);
    let at = facing_point(&w, ada, &t, &tree, z);
    blow(&mut w, ada, &t, at).expect("the blow is accepted");
    wait(&mut w, ada, 120);
    assert!(
        w.solids.bodies[&w.rooted_of(t.id).expect("rooted")].revision > 1,
        "wood came out of the bowed surface at {z:.1} m (bow {:.2} m, radius {:.3} m)",
        bow.length(),
        tree.surface_radius(z)
    );
}

#[test]
fn a_blow_at_the_flared_foot_notches() {
    let (mut w, ada, t, _tree, east, _north) = ada_by_a_tree();
    let r = _tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    // The flared foot is on the stem the solid carries (from 0 m): offered, accepted, cut.
    let at = facing_point(&w, ada, &t, &_tree, 0.02);
    blow(&mut w, ada, &t, at).expect("a blow at the foot is accepted");
    wait(&mut w, ada, 120);
    assert!(
        w.solids.bodies[&w.rooted_of(t.id).expect("rooted")].revision > 1,
        "wood came out at the foot"
    );
}

#[test]
fn client_offer_and_server_accept_agree_on_reach() {
    // A bowed birch, where the bowed surface point and the straight axis point are
    // far enough apart for the two old predicates to part near the boundary.
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    super::tools_items_tests::steel_axe(&mut w, ada);
    let (t, tree) = a_birch(&w);
    // Ada on the side the bow leans to at 1 m, where the bowed surface point stands
    // farthest from the straight axis point the old server judged by.
    let bow_side =
        (leaned(&w, &t) * tree.centreline_at(1.0).reject_from(DVec3::Z)).normalize_or(DVec3::X);
    let east = bow_side;
    // The one reach law both sides judge by (`creeer_sim::reach::within`), applied to the
    // surface point the client names: offer, accept and landed blow must agree, on both
    // sides of the 2.5 m boundary.
    for target_d in [2.40, 2.44, 2.48, 2.52, 2.56, 2.60] {
        let mut away = tree.radius(1.0) + 0.6;
        for _ in 0..4 {
            stand(&mut w, ada, &t, east, away);
            let at = facing_point(&w, ada, &t, &tree, 1.0);
            let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
            let hands = creeer_sim::reach::hands(centre, centre.normalize());
            away += target_d - (at - hands).length();
        }
        stand(&mut w, ada, &t, east, away);
        let at = facing_point(&w, ada, &t, &tree, 1.0);
        let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let hands = creeer_sim::reach::hands(centre, centre.normalize());
        let d = (at - hands).length();
        assert!(
            (d - target_d).abs() < 0.02,
            "staged {d:.2} m for {target_d} m"
        );
        let client_within = creeer_sim::reach::within(centre, centre.normalize(), at);
        let stem_mass = |w: &ServerWorld| {
            w.rooted_of(t.id)
                .and_then(|r| w.solids.bodies.get(&r))
                .map_or(0.0, |s| s.mass())
        };
        let before = stem_mass(&w);
        let accepted = blow(&mut w, ada, &t, at).is_ok();
        wait(&mut w, ada, 120);
        let after = stem_mass(&w);
        assert_eq!(
            client_within, accepted,
            "at {d:.2} m from the hands: client offers {client_within}, server accepts {accepted}"
        );
        assert_eq!(
            accepted,
            after < before,
            "at {d:.2} m: accepted {accepted} but stem mass went {before:.5} -> {after:.5} kg"
        );
    }
}

#[test]
fn a_standing_blow_with_the_haft_along_the_drive_keeps_the_across_grain_fallback() {
    // GS-3 round 1 (review minor 4): held haft parallel to the cast drive
    // makes the projected derived edge degenerate (edge ∥ drive). The
    // caller must then take its across-grain fallback (`horiz`) exactly —
    // not pass the parallel edge into sizing, which substitutes an
    // arbitrary orthonormal azimuth. The reference blow is the same
    // strike with a zero edge axis (the fallback by construction): both
    // must remove identical matter and leave identical face kinds.
    let run = |zero_edge: bool| -> (f64, bool) {
        let (mut w, ada, t, tree, east, north) = ada_by_a_tree();
        let r = tree.radius(0.7);
        // A diagonal stance: at the square-east azimuth sizing's arbitrary
        // orthonormal happens to coincide with `horiz` (measured: the
        // exact-parallel blow then matches the fallback even unfixed);
        // diagonal drive azimuths are where the substitution bites.
        let side = (east + north).normalize_or(east);
        stand(&mut w, ada, &t, side, r + 0.6);
        wait(&mut w, ada, 30);
        let at = facing_point(&w, ada, &t, &tree, 0.7);
        let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let up = centre.normalize();
        let eye = creeer_sim::reach::eye(centre, up);
        let look = (at - eye).normalize_or(DVec3::X);
        // The cast drive exactly as the handler computes it (stem-local
        // azimuth of the look), carried back to world: the haft snapped
        // onto it is parallel to `drive_dir` by construction, lean and
        // all — a world-horizontal haft would sit degrees off it.
        let turn = leaned(&w, &t);
        let inv = turn.conjugate();
        let aimed_local = inv * (at - t.base);
        let facing = (aimed_local - tree.centreline_at(0.7))
            .reject_from(DVec3::Z)
            .normalize_or(DVec3::X);
        let way_local = (inv * look).normalize_or(DVec3::X);
        let drive_local = way_local.reject_from(DVec3::Z).normalize_or(-facing);
        let drive_w = turn * drive_local;
        super::tools_items_tests3::steer_haft_along(&mut w, ada, drive_w);
        // Snap the held pose exactly onto the drive: a steered settle
        // lands degrees off, and the degenerate case pinned here is
        // exact parallelism (projected edge length ≤ 1e-9). No tick
        // runs between the snap and the blow.
        let axe = w.carried(ada).expect("the axe in hand");
        let ai = w.index(axe).unwrap();
        let q = w.world.bodies[ai].structure.orientation[0];
        let haft = q * DVec3::X;
        let want = if drive_w.dot(haft) < 0.0 {
            -drive_w
        } else {
            drive_w
        };
        w.world.bodies[ai].structure.orientation[0] =
            (creeer_math::glam::DQuat::from_rotation_arc(haft, want) * q).normalize();
        let mut locked = w.lock_head(ada).expect("the axe head");
        if zero_edge {
            locked.edge_axis_piece = DVec3::ZERO;
        }
        let swing = super::tools_items_tests::held_swing(&w, ada);
        let wood = w.forest().expect("trees").species[usize::from(t.species)]
            .wood
            .clone();
        let virgin = tree.stem_solid(0.0, tree.height, &wood).volume();
        w.contact_standing_tree(ada, t.id, at, look, (&swing, &locked))
            .expect("the blow lands");
        let solid = w.solids.bodies.get(&w.rooted_of(t.id).expect("rooted")).expect("the played stem");
        let split = solid.cells().iter().any(|c| {
            c.faces
                .iter()
                .any(|f| f.surface == creeer_sim::solid::FaceSurface::Split)
        });
        (virgin - solid.volume(), split)
    };
    let (parallel_vol, parallel_split) = run(false);
    let (fallback_vol, fallback_split) = run(true);
    println!(
        "haft-parallel removed {parallel_vol:.6e} m3 (split {parallel_split}); fallback {fallback_vol:.6e} m3 (split {fallback_split})"
    );
    assert!(fallback_vol > 0.0, "the fallback blow bit nothing");
    assert_eq!(
        parallel_vol, fallback_vol,
        "a haft-parallel blow must take the across-grain fallback exactly"
    );
    assert_eq!(
        parallel_split, fallback_split,
        "both blows must leave the same face kinds"
    );
}
