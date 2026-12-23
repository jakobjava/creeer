//! Machines in a save, and the powered saw's physics (G3.1, GS-13): parts and belts survive
//! save/load; the saw works any workable solid only by feeding, and lays its dust in one
//! heap. (Split from `mech_tests` at the 400-line limit.)

use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::message::{MechCommand, MechSpec};
use std::sync::Arc;

/// A spruce rod (r = 0.12 m, 1.45 m) laid with its axis along `north` at
/// `height` (m) over the ground east of spawn, staged-promoted so its mass
/// ledger is the solid's own: `(world, rod, centre, up, north, promoted_kg)`.
#[allow(clippy::type_complexity)]
pub(super) fn rod_world(height: f64) -> (super::ServerWorld, EntityId, DVec3, DVec3, DVec3, f64) {
    use creeer_sim::items::{Form, Item, Piece};
    let mut w = super::tests::world();
    w.creative = true;
    let up = w.spawn.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let centre = w.ground_under(w.spawn + east * 3.0) + up * height;
    let rho = w
        .items
        .densities
        .as_ref()
        .and_then(|d| d.of("spruce_green"))
        .unwrap_or(550.0);
    let rod = Item::Piece(
        Piece::solid(
            "spruce_green",
            rho,
            Form::Rod {
                radius: 0.12,
                length: 1.45,
            },
        ),
        Vec::new(),
    );
    let id = w.add_item(rod, centre, true);
    {
        let x = north.normalize();
        let y = up.reject_from(x).normalize();
        let q =
            DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(x, y, x.cross(y))).normalize();
        let i = w.index(id).unwrap();
        let body = &mut w.world.bodies[i];
        body.structure.orientation[0] = q;
        body.structure.position[0] = centre;
        body.solver.reset_history(&body.structure.clone());
    }
    // The ledger is the piece the player had (its body's mass), before
    // promotion facets it into stem cells.
    let promoted = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    let staged = w
        .ensure_solid(id)
        .expect("the rod promotes")
        .0
        .mass_properties()
        .0;
    assert!(
        (staged - promoted).abs() < 0.01 * promoted,
        "staged stem facets the piece by <1%: {staged} vs {promoted} kg"
    );
    (w, id, centre, up, north, promoted)
}

/// Mounts a saw blade of `radius`/`kerf` on a world axle at `at` along
/// `axis`, with a hand crank on the same shaft: `(saw_id, crank_id)`. The
/// blade is the catalogue hardened steel at the reference pitch (the
/// pre-GS-13 head, so every existing pin keeps today's numbers).
pub(super) fn mount_blade(
    w: &mut super::ServerWorld,
    at: DVec3,
    axis: DVec3,
    radius: f64,
    kerf: f64,
) -> (u32, u32) {
    mount_blade_head(w, at, axis, radius, kerf, 0.008, "steel_hardened")
}

/// [`mount_blade`] with the blade's tooth pitch (m) and head material id
/// stated (GS-13: both are mount-time spec data).
pub(super) fn mount_blade_head(
    w: &mut super::ServerWorld,
    at: DVec3,
    axis: DVec3,
    radius: f64,
    kerf: f64,
    pitch: f64,
    head_material: &str,
) -> (u32, u32) {
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at,
            axis,
            radius: 0.04,
            length: 0.6,
        },
        None,
    )
    .unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Saw {
                radius,
                kerf,
                pitch,
                head_material: head_material.to_owned(),
            },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Crank { arm_radius: 0.30 },
            along: 0.25,
        },
        None,
    )
    .unwrap();
    let view = w.mech_view();
    let saw = view
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Saw { .. }))
        .unwrap()
        .id;
    let crank = view
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Crank { .. }))
        .unwrap()
        .id;
    (saw, crank)
}

/// Sets a body's velocity outright (the harness's hand feeding work it):
/// what the body's material point carries into the next tick's contact.
pub(super) fn set_velocity(w: &mut super::ServerWorld, id: EntityId, v: DVec3) {
    let i = w.index(id).unwrap();
    w.world.bodies[i].structure.velocity[0] = v;
}

/// One tick of the body let down on a bench: its guides hold it aside and square, free to move
/// along `up`, and bear all of its weight but `press` (N; more than its weight: pressed down).
/// A blade is solid (ADR-0126): work carried into it at a fixed speed, as these tests once did,
/// asks some 3 kW of a hand's 60 W and only stops it.
pub(super) fn let_down(w: &mut super::ServerWorld, id: EntityId, up: DVec3, press: f64) {
    // (A piece's first cut turns its body's frame to its solid's.)
    let align = w.ensure_solid(id).expect("workable").1;
    let whole = !w.solids.bodies.contains_key(&id);
    let i = w.index(id).unwrap();
    let at = w.world.bodies[i].structure.position[0];
    let turn = w.world.bodies[i].structure.orientation[0];
    let gravity = (w.world.planet.as_ref()).map_or(DVec3::ZERO, |p| p.acceleration(at));
    let hold = |w: &mut super::ServerWorld, turn: DQuat, load: DVec3| {
        let Some(i) = w.index(id) else { return };
        let body = &mut w.world.bodies[i];
        body.wake();
        let s = &mut body.structure;
        s.position[0] = at + up * (s.position[0] - at).dot(up);
        s.orientation[0] = turn;
        s.velocity[0] = up * s.velocity[0].dot(up);
        s.angular_velocity[0] = DVec3::ZERO;
        s.load[0] = load;
    };
    let mass = w.world.bodies[i].structure.total_mass();
    hold(w, turn, -gravity * mass - up * press);
    w.step();
    let promoted = whole && w.solids.bodies.contains_key(&id);
    let turn = if promoted {
        (turn * align).normalize()
    } else {
        turn
    };
    hold(w, turn, DVec3::ZERO);
}

/// Total mass (kg) of every committed solid.
pub(super) fn solids_mass(w: &super::ServerWorld) -> f64 {
    w.solids
        .bodies
        .values()
        .map(|s| s.mass_properties().0)
        .sum()
}

/// `(mass kg, heap count)` of laid single-material `Bulk` of `material`.
pub(super) fn dust_mass(w: &super::ServerWorld, material: &str) -> (f64, usize) {
    use creeer_sim::items::Item;
    let (mut mass, mut heaps) = (0.0, 0);
    for (item, ..) in w.items.laid.values() {
        if let Item::Bulk(b) = item
            && b.composition.len() == 1
            && b.composition[0].0 == material
        {
            mass += b.mass;
            heaps += 1;
        }
    }
    (mass, heaps)
}

#[test]
fn mech_parts_survive_a_save_load() {
    let mut w = super::tests::world();
    w.creative = true;
    let up = w.spawn.normalize();
    let at = w.spawn + up * 1.2;
    let axis = DVec3::X;
    for cmd in [
        MechCommand::MountAxle {
            host: None,
            at,
            axis,
            radius: 0.05,
            length: 1.0,
        },
        MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Pulley { radius: 0.2 },
            along: 0.3,
        },
        MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Saw {
                radius: 0.28,
                kerf: 0.004,
                pitch: 0.008,
                head_material: "steel_hardened".into(),
            },
            along: -0.3,
        },
        MechCommand::MountAxle {
            host: None,
            at: at + DVec3::new(1.5, 0.4, 0.0),
            axis,
            radius: 0.05,
            length: 1.0,
        },
        MechCommand::Attach {
            axle: 4,
            spec: MechSpec::Pulley { radius: 0.2 },
            along: 0.0,
        },
        MechCommand::LinkBelt {
            a: 2,
            b: 5,
            pretension: 300.0,
        },
    ] {
        w.apply_mech(&cmd, None).expect("mech setup applies");
    }
    for _ in 0..30 {
        w.step();
    }
    let before = w.mech_view();
    assert_eq!(before.parts.len(), 5, "two axles and their attachments");
    assert_eq!(before.belts.len(), 1, "the belt linking them");
    assert!(
        before.parts.iter().any(|p| matches!(
            p.spec,
            MechSpec::Saw { kerf, .. } if (kerf - 0.004).abs() < 1e-12
        )),
        "the saw blade with its kerf is mounted"
    );
    let loaded =
        super::ServerWorld::from_save(Arc::clone(&w.data), w.to_save(), super::tests::terrain());
    let after = loaded.mech_view();
    assert_eq!(after.parts, before.parts, "every part survives the save");
    assert_eq!(after.belts.len(), 1, "the belt survives the save");
    // A part mounted after the load gets a fresh id, never a restored one.
    let mut loaded = loaded;
    loaded
        .apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at: at + DVec3::new(0.0, 2.0, 0.0),
                axis,
                radius: 0.04,
                length: 0.6,
            },
            None,
        )
        .expect("mounting after load applies");
    let view = loaded.mech_view();
    let fresh = view.parts.iter().map(|p| p.id).max().unwrap();
    assert_eq!(
        view.parts.iter().filter(|p| p.id == fresh).count(),
        1,
        "no id is issued twice"
    );
    assert!(fresh > 5, "the next id continued past the restored parts");
}

#[test]
fn powered_saw_cuts_only_by_feeding_and_keeps_its_dust_in_one_heap() {
    // The rod (promoted mass ledger in `rod_world`), blade at its station
    // with its plane across the rod (axis along the rod), cranked to speed.
    let (mut w, id, centre, up, north, promoted) = rod_world(0.9);
    let (saw_id, crank) = mount_blade(&mut w, centre, north, 0.18, 0.004);
    let ada = w.avatar_of("ada");
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    let set_centre = |w: &mut super::ServerWorld, at: DVec3| {
        let i = w.index(id).unwrap();
        w.world.bodies[i].structure.position[0] = at;
    };
    // Rod held over the blade, stationary, 1 cm off its rim (0.18 + 0.12 m
    // between the centres; matter cannot stand in the disc before it is
    // cut): nothing is fed, so spinning takes nothing — no accumulated
    // depth to jump a threshold later.
    let base = centre + up * 0.31;
    set_centre(&mut w, base);
    for _ in 0..90 {
        set_centre(&mut w, base);
        set_velocity(&mut w, id, DVec3::ZERO);
        w.step();
    }
    let speed = w
        .mech_view()
        .parts
        .iter()
        .find(|p| p.id == saw_id)
        .unwrap()
        .speed;
    assert!(
        speed.abs() > 8.0,
        "cranked blade is at cutting speed: {speed} rad/s"
    );
    assert!(
        w.solids.bodies.is_empty(),
        "spinning against stationary wood promotes nothing"
    );
    assert_eq!(
        dust_mass(&w, "spruce_green").0,
        0.0,
        "a stationary workpiece loses nothing to a spinning blade"
    );
    let still = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    for _ in 0..10 {
        set_centre(&mut w, base);
        set_velocity(&mut w, id, DVec3::ZERO);
        w.step();
    }
    let after = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    assert!(
        (after - still).abs() < 1e-9,
        "stationary rod mass kept: {still} -> {after} kg"
    );
    // Let the rod down on the blade, on the bench's guides, by 200 N of
    // its weight: the groove completes and the rod severs.
    let mut severed = false;
    for _ in 0..12_000 {
        let_down(&mut w, id, up, 200.0);
        if w.solids.bodies.len() >= 2 {
            severed = true;
            break;
        }
    }
    assert!(
        severed,
        "fed through, the rod is cut in two: {} solids",
        w.solids.bodies.len()
    );
    let (dust, heaps) = dust_mass(&w, "spruce_green");
    let total = solids_mass(&w) + dust;
    // Tolerance 2e-3 rel (measured drift 1.1e-3): the shared commit rebuild
    // (`commit_solid`, not this path) re-derives fragment cells at the first
    // splits and their cached volumes gain ~0.1% once; the powered path's own
    // ledger (solids + dust) is exact on every tick after (dust is the clip's
    // removed volume at the solid's density). Recorded in the ADR addendum.
    assert!(
        (total - promoted).abs() < 2e-3 * promoted,
        "mass conserved: promoted {promoted:.4} kg = solids + dust {total:.4} kg"
    );
    assert_eq!(heaps, 1, "all the kerf dust lies in one heap at the blade");
    // And once severed, more spinning against the held pieces takes nothing.
    let settled = solids_mass(&w);
    let pieces: Vec<EntityId> = w.solids.bodies.keys().copied().collect();
    for _ in 0..5 {
        for &pid in &pieces {
            set_velocity(&mut w, pid, DVec3::ZERO);
        }
        w.step();
    }
    assert!(
        (solids_mass(&w) - settled).abs() < 1e-9,
        "cut pieces are not cut further while stationary"
    );
}
