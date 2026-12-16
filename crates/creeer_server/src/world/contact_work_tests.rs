//! Integration tests for unified `ContactWork` (`ADR-0046`): grain-cleaving a felled log into
//! two independent solid bodies with the held axe rolled a quarter turn, plus bow-saw kerf cutting.

use super::strike_aim_tests::strike_tree_command;
use super::trees_tests::{axehand, put, stand, wait};
use super::*;
use creeer_net::message::Target;

#[test]
fn a_clean_log_cleaves_along_grain_into_two_solid_halves() {
    let (mut w, ada, t, tree, _east) = axehand();
    let axe = w.carried(ada).expect("the feller's axe in hand");
    let (piece_from, piece_to) = (0.5, 2.0_f64.min(tree.crown_base - 0.1).max(1.4));
    let spawn = w.spawn();
    let feet = w.ground_under(spawn);
    let up = feet.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    // The flattest ground near spawn for the log (deterministic ±2 m grid):
    // on the slope east of spawn the swings rolled it metres downhill (25 m
    // in one settle-and-raise, measured), fanning stations from their overlap.
    let mut spot = feet + east * 0.7;
    let mut best = f64::INFINITY;
    for i in -4..=4 {
        for j in -4..=4 {
            #[allow(clippy::cast_precision_loss)]
            let c = spawn + east * (0.7 + 0.5 * i as f64) + north * (0.5 * j as f64);
            let h = |q: DVec3| w.ground_under(q).dot(up);
            let score = (h(c + east * 0.5) - h(c - east * 0.5)).abs()
                + (h(c + north * 0.5) - h(c - north * 0.5)).abs();
            if score < best {
                best = score;
                spot = w.ground_under(c);
            }
        }
    }
    let horiz_turn =
        creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, east.cross(up).normalize());
    let wood_id = w.trees.forest.as_ref().expect("forest").species[usize::from(t.species)]
        .wood
        .clone();
    // The log as a fall now leaves it: a born stem solid (clean of branches here).
    let mut solid = tree.stem_solid(piece_from, piece_to, &wood_id);
    let shift = solid.recenter();
    let body = super::solids::body_for_solid(
        &solid,
        spot + up * 0.25 + horiz_turn * shift,
        horiz_turn,
        w.items.densities.as_ref(),
    )
    .expect("log body");
    let log_id = w.add_body(body, None);
    w.solids.bodies.insert(log_id, solid);
    w.solids.stems.insert(log_id, t.id);
    wait(&mut w, ada, 30);
    // Chock the log between two rocks, as a player wedges it before riving:
    // otherwise each swing rolls it during the raise, fanning crack planes.
    for sign in [-1.0, 1.0] {
        let (p, orient) = {
            let s = &w.world.bodies[w.index(log_id).unwrap()].structure;
            (s.position[0], s.orientation[0])
        };
        let side = (orient * DVec3::X - east * (orient * DVec3::X).dot(east)).normalize();
        let rock = creeer_sim::items::Piece::solid(
            "granite",
            2650.0,
            creeer_sim::items::Form::Lump {
                size: DVec3::splat(0.6),
            },
        );
        w.add_item(
            creeer_sim::items::Item::Piece(rock, Vec::new()),
            p + side * (0.45 * sign),
            false,
        );
        wait(&mut w, ada, 60);
    }
    // Turn the held axe (haft onto the log's grain; the player's Turn
    // pose, steered through the hands and held there through every swing
    // below): the edge locked along the haft then lies along the grain
    // at every blow, as the deleted blade mode once commanded
    // (GS-3, ADR-0071 D2b). A wedge's
    // crack runs its energy reach along the grain from the blow (the
    // calibrated reach for this axe on a 1.5 m log, centred on the hit), so
    // riving is successive swings walking along the log, each station's crack
    // overlapping the last until the split runs end to end (ADR-0052).
    let grain = super::tools_items_tests3::grain_world(&w, log_id);
    let rolled = super::tools_items_tests3::steer_haft_along(&mut w, ada, grain);
    let mut station = -0.78;
    while station <= 0.78 && w.solids.bodies.len() < 2 {
        // Each swing's impulse can roll the log metres during its raise,
        // so a station may take a few swings, re-aimed from the settled
        // pose each time, exactly as a player re-aims at a rolling log.
        // Stations sit 0.04 m apart (this blow's crack reach at this
        // incidence is only ~0.1 m): a swing aimed inside an earlier
        // crack's groove whiffs or grazes bark, and the next station
        // beyond the crack tip bites.
        for _attempt in 0..3 {
            let Some(&target_id) = w.solids.bodies.keys().next() else {
                break;
            };
            super::tools_items_tests3::steer_held_turn(&mut w, ada, rolled, 60);
            let (p, orient) = {
                let s = &w.world.bodies[w.index(target_id).unwrap()].structure;
                (s.position[0], s.orientation[0])
            };
            // Stand beside this station at a fixed body-relative offset
            // (the chock keeps the log's pose frozen): every swing then
            // arrives with the same body-frame geometry — the same crack
            // plane — instead of fanning with the terrain height under
            // each station. `put` teleports the avatar to the feet point;
            // no ground snap, so the offset is exact.
            let g = p + orient * DVec3::new(0.7, 0.0, station);
            // Put the axe down before the teleport (a carried axe teleported
            // beside the log can clip it and knock it off its chock), and take
            // it up again once she stands there.
            if w.carried(ada) == Some(axe) {
                w.apply(&Command::Drop, Some(ada)).unwrap();
            }
            put(&mut w, ada, g);
            super::tools_items_tests3::steer_held_turn(&mut w, ada, rolled, 10);
            if let Some(item) = w.remove_item(axe) {
                w.put_in_hands(ada, item).ok();
                super::tools_items_tests3::steer_held_turn(&mut w, ada, rolled, 30);
            }
            let (p, orient) = {
                let s = &w.world.bodies[w.index(target_id).unwrap()].structure;
                (s.position[0], s.orientation[0])
            };
            let at = w
                .ensure_solid(target_id)
                .and_then(|(sol, align)| {
                    let turn = orient * align;
                    sol.raycast(DVec3::new(1.0, 0.0, station), DVec3::NEG_X, 3.0)
                        .map(|h| p + turn * h.point)
                })
                .unwrap_or_else(|| p + orient * DVec3::new(tree.radius(1.0), 0.0, station));
            #[allow(clippy::cast_precision_loss)]
            let now = w.tick as f64;
            // A strike the avatar cannot reach from here (the log settled
            // a little during the wait) is a whiff, not a test failure:
            // the next attempt re-puts and re-aims.
            let swung = w
                .apply(
                    &Command::Strike {
                        target: Target {
                            body: Some(target_id),
                            at,
                            seen: now,
                        },
                        started: now,
                    },
                    Some(ada),
                )
                .is_ok();
            if !swung {
                continue;
            }
            // A full swing cycle (2 s) plus margin, so the next swing is ready.
            super::tools_items_tests3::steer_held_turn(&mut w, ada, rolled, 180);
            let notes = w.take_notes();
            let bit = notes.iter().any(|(_, n)| n.contains("split"));
            if w.solids.bodies.len() >= 2 || bit {
                break;
            }
        }
        station += 0.04;
    }
    assert!(
        w.solids.bodies.len() >= 2,
        "turning blade along grain must cleave the log into >= 2 solid halves, got {}",
        w.solids.bodies.len()
    );
}

/// A loose rod (1.2 m spruce stick) laid beside ada, with the world-+X
/// rod axis and a surface strike point on top of it.
fn loose_rod(w: &mut ServerWorld, ada: EntityId) -> (EntityId, DVec3, DVec3, DVec3) {
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(w, ada, feet);
    wait(w, ada, 10);
    let stick = creeer_sim::items::Piece::solid(
        "spruce_green",
        800.0,
        creeer_sim::items::Form::Rod {
            radius: 0.02,
            length: 1.2,
        },
    );
    let at = feet + up * 0.05 + east * 0.6;
    let id = w.add_item(creeer_sim::items::Item::Piece(stick, Vec::new()), at, false);
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let (pos, turn) = (s.position[0], s.orientation[0]);
    let axis = turn * DVec3::X;
    let up_on_rod = (up - axis * up.dot(axis)).normalize();
    let top = pos + up_on_rod * 0.02;
    (id, top, -up, axis)
}

/// C6: tapping a lying stick with bare hands must not rotate its physics
/// body. Promotion to a `+Z` stem used to rotate the body in place
/// before any cut was committed, so a blunt tap left the collision
/// broadside-on where the drawn stick was not.
#[test]
fn c6_blunt_tap_on_a_rod_leaves_its_pose_and_kind_alone() {
    let (mut w, ada, _t, _tree, _east) = axehand();
    let (id, top, way, axis0) = loose_rod(&mut w, ada);
    let out = w.work_entity(
        Some(ada),
        id,
        (top, way),
        (20.0, 0.0, &super::tests::fist()),
    );
    assert_eq!(
        out.map(|d| d.removed_m3),
        Some(0.0),
        "bare hands only bruise the stick"
    );
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let axis1 = s.orientation[0] * DVec3::X;
    assert!(
        (axis1 - axis0).length() < 1e-9,
        "rod axis moved on an uncommitted hit: {axis0:?} -> {axis1:?}"
    );
    assert!(
        w.items.bodies.contains_key(&id),
        "an uncommitted promotion must leave the item registry alone"
    );
    assert!(
        !w.solids.bodies.contains_key(&id),
        "the stick must not become a solid before a cut commits"
    );
}

/// C6 (commit side) and H8: a real axe notch commits the promotion: the
/// stem (+Z solid frame) then lies exactly along the rod's original
/// +X axis, and the solid's mass is the rod's analytic pi r^2 L rho
/// minus the notch chips, not the inscribed octagon's 90% of it.
#[test]
fn c6_and_h8_committed_rod_cut_aligns_the_stem_and_keeps_the_mass() {
    let (mut w, ada, _t, _tree, _east) = axehand();
    let (id, top, way, axis0) = loose_rod(&mut w, ada);
    // (The feller's spawned axe is already in hand, W3-4.)
    let analytic = std::f64::consts::PI * 0.02 * 0.02 * 1.2 * 800.0;
    // GS-3 staging: haft across the rod's grain (the notch pose). The
    // rod may be nudged a fraction of a degree while the axe settles
    // beside it, so its axis is re-read after steering.
    let up = w.world.bodies[w.index(id).unwrap()].structure.position[0].normalize();
    super::tools_items_tests3::steer_haft_along(&mut w, ada, axis0.cross(up));
    let axis0 = w.world.bodies[w.index(id).unwrap()].structure.orientation[0] * DVec3::X;
    let locked = w.lock_head(ada).expect("the axe in hand");
    let out = w.work_entity(Some(ada), id, (top, way), (95.0, 0.0, &locked));
    assert!(
        out.is_some_and(|d| d.removed_m3 > 0.0),
        "the axe must bite the rod, got {out:?}"
    );
    let solid = w
        .solids
        .bodies
        .get(&id)
        .expect("committed cut promotes the rod to a solid")
        .clone();
    assert!(!w.items.bodies.contains_key(&id));
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let stem_axis = s.orientation[0] * DVec3::Z;
    assert!(
        (stem_axis - axis0).length() < 1e-6,
        "stem axis {stem_axis:?} must lie along the rod axis {axis0:?}"
    );
    let removed_mass = out.unwrap().removed_m3 * solid.density;
    let expected = analytic - removed_mass;
    let rel = (solid.mass() - expected).abs() / expected;
    assert!(
        rel < 0.01,
        "solid mass {} vs analytic-minus-notch {expected} (rel {rel})",
        solid.mass()
    );
}

#[test]
fn a_saved_notch_replays_at_the_depth_it_was_played() {
    // LAWS 4/10 (ADR-0048): the depth a player chops into a standing tree
    // must be the depth a save keeps and a load rebuilds. The played depth
    // is measured on the live solid along the notch's azimuth; the
    // replayed depth the same way on the solid rebuilt from the
    // loaded Cut summary, exactly as the next strike would build it.
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    for _ in 0..4 {
        let strike = strike_tree_command(&w, ada, &t, &tree, 0.7);
        w.apply(&strike, Some(ada)).unwrap();
        wait(&mut w, ada, 120);
    }
    // Measure along the notch's own azimuth in stem-local space (the tree's
    // yaw is arbitrary, so world east is not local +X), from the uncut solid's
    // own surface on the same ray (the stem's true surface is its centreline
    // radius, flare included — deeper than the analytic radius `r`). The
    // rooted stem piece is in stem frame (blows commit in place), so both
    // solids measure in the same coordinates.
    let uncut = tree.stem_solid(0.0, tree.height, "spruce_green");
    let measure = |solid: &creeer_sim::solid::SolidBody, azimuth: f64| -> f64 {
        let dir = DVec3::new(
            creeer_math::det::cos(azimuth),
            creeer_math::det::sin(azimuth),
            0.0,
        );
        let origin = DVec3::new(0.0, 0.0, 0.7) + dir * (r + 0.6);
        let ref_proj = uncut
            .raycast(origin, -dir, 2.0)
            .map_or(2.0 * r, |h| h.point.dot(dir));
        solid
            .raycast(origin, -dir, 2.0)
            .map_or(2.0 * r, |h| ref_proj - h.point.dot(dir))
    };
    let azimuth = {
        let forest = w.forest().expect("trees");
        let species = &forest.species[usize::from(t.species)];
        let leaned =
            creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
        let ada_pos = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let local = leaned.conjugate() * (ada_pos - t.base);
        let from = (local - tree.centreline_at(0.7)).reject_from(DVec3::Z);
        creeer_math::det::atan2(from.y, from.x)
    };
    let played_solid = w
        .solids
        .bodies
        .get(&w.rooted_of(t.id).expect("rooted"))
        .expect("the played solid")
        .clone();
    let played = measure(&played_solid, azimuth);
    println!("played depth {played:.3} m (radius {r:.3})");
    assert!(played > 0.03, "four blows must bite: {played}");
    let save = w.to_save();
    let back = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&save.to_bytes()).unwrap(),
        super::tests::terrain(),
    );
    assert!(back.trees.cuts.is_empty(), "no cut summary is kept any more");
    let loaded_solid = back
        .solids
        .bodies
        .get(&back.rooted_of(t.id).expect("the loaded rooted tree"))
        .expect("the loaded stem")
        .clone();
    let replayed = measure(&loaded_solid, azimuth);
    println!("loaded depth {replayed:.3} m");
    // The loaded stem is the played solid itself (its spec rides the save):
    // the notch measures the same within the facet tolerance of the raycast,
    // and the mass is identical — no replay approximation (GS-9).
    assert!(
        (replayed - played).abs() <= 0.02_f64.max(0.3 * played),
        "loaded {replayed} vs played {played}"
    );
    assert!(
        (loaded_solid.mass() - played_solid.mass()).abs() <= 1e-9 * played_solid.mass(),
        "loaded stem mass {} vs played {}",
        loaded_solid.mass(),
        played_solid.mass()
    );
}

#[test]
fn striking_a_solid_with_no_material_law_is_refused_not_panicked() {
    // A grain-carrying solid of a loose ground ("soil" has no law in the packs):
    // the strike must refuse cleanly (review blocker 2), never panic.
    let (mut w, ada, _t, _tree, east) = axehand();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    put(&mut w, ada, feet);
    let solid = creeer_sim::solid::SolidBody::from_base(
        creeer_sim::solid::SolidBase::Box {
            half: DVec3::splat(0.15),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "soil",
        1500.0,
        Some(DVec3::Z),
    );
    let at = feet + east * 0.5 + up * 0.2;
    let body = super::solids::body_for_solid(
        &solid,
        at,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid.clone());
    let before = solid.volume();
    let removed = w.work_entity(
        Some(ada),
        id,
        (at + up * 0.4, -up),
        (100.0, 0.0, &super::tests::fist()),
    );
    assert_eq!(removed.map(|d| d.removed_m3), Some(0.0));
    let after = w.solids.bodies.get(&id).expect("solid kept").volume();
    assert!((after - before).abs() < 1e-12, "{before} -> {after}");
}
