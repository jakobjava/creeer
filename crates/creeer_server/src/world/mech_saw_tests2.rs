//! The powered saw refuses a stem still joined to its branches (split from
//! `mech_saw_tests` for the 400-line rule).

use super::trees_tests::{axehand, stand, strike_until, tree_is_down, wait};
use creeer_math::glam::DVec3;
use creeer_net::message::{MechCommand, MechSpec};
use creeer_sim::mech_world::SawHit;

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
        w.apply_saw_hits(&[SawHit {
            saw_id: 2,
            entity: id.0,
            power_w: 1.0,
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
