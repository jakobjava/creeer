//! Machines in a save, and the powered saw's physics (G3.1): parts and belts survive
//! save/load; the saw refuses crowned trunks, cuts only by feeding, and lays its dust in one
//! heap. (Split from `mech_tests` at the 400-line limit.)

use super::trees_tests::{axehand, stand, strike_until, tree_is_down, wait};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{MechCommand, MechSpec};
use creeer_sim::mech_world::SawHit;
use std::sync::Arc;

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
fn power_saw_refuses_a_stem_still_joined_to_its_branches() {
    let (mut w, ada, t, tree, east) = axehand();
    stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
    let is_down = |w: &super::ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 600, is_down);
    wait(&mut w, ada, 60);
    let id = *w
        .solids
        .stems
        .keys()
        .find(|&&id| w.has_kept_branches(id))
        .expect("the freshly down trunk still carries its crown");
    assert!(
        !w.is_sawable_timber(id),
        "a crowned part is not sawable timber"
    );
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let mass_before = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    let laid_before: f64 = w.items.laid.values().map(|(item, ..)| item.mass()).sum();
    // Mount a spinning-sized blade right at the trunk and strike it repeatedly, as a fed
    // sawbench would present it.
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at: pos,
            axis: DVec3::X,
            radius: 0.05,
            length: 0.8,
        },
        None,
    )
    .unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Saw {
                radius: 0.3,
                kerf: 0.004,
            },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    for _ in 0..10 {
        w.advance_saw_cuts(&[SawHit {
            saw_id: 2,
            entity: id.0,
            at: pos,
        }]);
    }
    assert!(
        w.solids.bodies.contains_key(&id),
        "the stem is a born solid (the saw neither promoted nor replaced it)"
    );
    assert!(
        w.has_kept_branches(id),
        "the crown is still joined after the refused sawing"
    );
    let mass_after = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    let laid_after: f64 = w.items.laid.values().map(|(item, ..)| item.mass()).sum();
    assert!(
        (mass_after - mass_before).abs() < 1e-9 && (laid_after - laid_before).abs() < 1e-9,
        "crown mass kept: body {mass_before} -> {mass_after} kg, laid dust unchanged"
    );
}

#[test]
fn powered_saw_cuts_only_by_feeding_and_keeps_its_dust_in_one_heap() {
    use creeer_sim::items::{Form, Item, Piece};
    let mut w = super::tests::world();
    w.creative = true;
    let up = w.spawn.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let centre = w.ground_under(w.spawn + east * 3.0) + up * 0.5;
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
    // Promote first, so the mass ledger below is the solid's own. (Staged
    // promotion returns `(solid, align)`; the ledger reads the solid.)
    let promoted = w
        .ensure_solid(id)
        .expect("the rod promotes")
        .0
        .mass_properties()
        .0;
    // Blade at the rod's station, its plane across the rod (axis along the rod).
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at: centre,
            axis: north,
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
                radius: 0.18,
                kerf: 0.004,
            },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    let hit = SawHit {
        saw_id: 2,
        entity: id.0,
        at: centre,
    };
    let solid_mass = |w: &super::ServerWorld| -> f64 {
        w.solids
            .bodies
            .values()
            .map(|s| s.mass_properties().0)
            .sum()
    };
    let dust = |w: &super::ServerWorld| -> (f64, usize) {
        let mut mass = 0.0;
        let mut heaps = 0;
        for (item, ..) in w.items.laid.values() {
            if let Item::Bulk(b) = item
                && b.composition.len() == 1
                && b.composition[0].0 == "spruce_green"
            {
                mass += b.mass;
                heaps += 1;
            }
        }
        (mass, heaps)
    };
    // Rod held high against the blade: the disc (r = 0.18 m) reaches only its lower part,
    // so the first pass grooves it without severing.
    let set_centre = |w: &mut super::ServerWorld, at: DVec3| {
        let i = w.index(id).unwrap();
        w.world.bodies[i].structure.position[0] = at;
    };
    set_centre(&mut w, centre + up * 0.20);
    w.advance_saw_cuts(&[hit]);
    let (dust1, _) = dust(&w);
    assert!(dust1 > 0.0, "the blade's first pass took its kerf of dust");
    assert_eq!(w.solids.bodies.len(), 1, "grooved, not severed");
    let after_groove = solid_mass(&w);
    // Left spinning against the stationary rod, the blade takes nothing more: there is no
    // accumulated depth to jump a threshold later.
    for _ in 0..10 {
        w.advance_saw_cuts(&[hit]);
    }
    assert!(
        (solid_mass(&w) - after_groove).abs() < 1e-9,
        "a stationary workpiece loses nothing to a spinning blade"
    );
    // Feed the rod down through the blade: the groove completes and the rod severs.
    set_centre(&mut w, centre);
    w.advance_saw_cuts(&[hit]);
    assert!(
        w.solids.bodies.len() >= 2,
        "fed through, the rod is cut in two: {} solids",
        w.solids.bodies.len()
    );
    let (dust_mass, heaps) = dust(&w);
    let total = solid_mass(&w) + dust_mass;
    assert!(
        (total - promoted).abs() < 1e-4 * promoted,
        "mass conserved: promoted {promoted:.4} kg = solids + dust {total:.4} kg"
    );
    assert_eq!(heaps, 1, "all the kerf dust lies in one heap at the blade");
    // And once severed, more spinning against the pieces takes nothing.
    let settled = solid_mass(&w);
    for _ in 0..5 {
        w.advance_saw_cuts(&[hit]);
    }
    assert!(
        (solid_mass(&w) - settled).abs() < 1e-9,
        "cut pieces are not cut further while stationary"
    );
}
