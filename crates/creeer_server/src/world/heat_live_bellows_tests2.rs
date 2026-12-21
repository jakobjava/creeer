use super::*;
use crate::world::heat_live_bellows_tests::{
    bag_item, nozzle_item, settle, stage_hinged, stage_matter,
};
use creeer_math::glam::DQuat;
use creeer_net::message::{Command, Target};
use creeer_sim::items::{Form, Item, Piece};

#[test]
fn unhinged_boards_do_not_form_a_chamber() {
    let (mut w, ada, a, _b, _east) = stage_hinged(false);
    let up = character::plumb(
        &w.world,
        w.world.bodies[w.index(a).unwrap()].structure.position[0],
    );
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let (e2, _) = creeer_terrain::geology::deposits::tangent_frame(character::plumb(&w.world, me));
    let north = up.cross(e2);
    let bagbody = super::item_bodies::body_of(
        &bag_item(),
        w.world.bodies[w.index(a).unwrap()].structure.position[0]
            + e2 * 0.05
            + north * 0.0
            + up * 0.025,
        w.items.densities.as_ref(),
    );
    let bag = w.add_unlifted(bagbody);
    w.items.bodies.insert(bag, bag_item());
    let nitem = nozzle_item(0.002);
    let nbody = super::item_bodies::body_of(
        &nitem,
        w.world.bodies[w.index(a).unwrap()].structure.position[0]
            + e2 * 0.05
            + north * 0.0
            + up * 0.025,
        w.items.densities.as_ref(),
    );
    let nozzle = w.add_unlifted(nbody);
    w.items.bodies.insert(nozzle, nitem);
    settle(&mut w, ada, 60);
    assert!(
        w.chambers.iter().all(|c| !c.formed),
        "unhinged boards form no chamber"
    );
}

#[test]
fn a_solid_stick_nozzle_forms_no_chamber() {
    let (mut w, ada, a, b, _east) = stage_hinged(true);
    let (_bag, _nozzle, _h, _ax) = stage_matter(&mut w, ada, a, b, 0.0);
    settle(&mut w, ada, 60);
    assert!(
        w.chambers.iter().all(|c| !c.formed),
        "a boreless stick nozzle: no chamber"
    );
}

#[test]
fn a_fastened_truss_is_no_single_board_slab() {
    let mut w = super::tests::world();
    w.creative = true;
    let ada = w.avatar_of("ada");
    settle(&mut w, ada, 60);
    let me = super::building_tests::centre(&w, ada);
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let _north2 = up.cross(east);
    let ground = w.ground_under(me + east * 1.2);
    let pole = || {
        Item::Piece(
            Piece::solid(
                "spruce_green",
                800.0,
                Form::Rod {
                    radius: 0.025,
                    length: 1.6,
                },
            ),
            Vec::new(),
        )
    };
    let below = w.add_item(pole(), ground + up * 0.03, true);
    let above = w.add_item(pole(), ground + up * 0.09, true);
    {
        let i = w.index(above).unwrap();
        let s = &mut w.world.bodies[i].structure;
        s.orientation[0] =
            DQuat::from_axis_angle(up, std::f64::consts::FRAC_PI_2) * s.orientation[0];
    }
    settle(&mut w, ada, 90);
    let j = w.index(above).unwrap();
    let touch = w
        .world
        .touching(j, 0.005)
        .into_iter()
        .find(|t| t.other.is_some_and(|(k, _)| k == w.index(below).unwrap()))
        .expect("they cross");
    let target = Target {
        body: Some(above),
        at: touch.point,
        seen: w.tick as f64,
    };
    w.apply(
        &Command::Fasten {
            target,
            fastener: "nail_100".into(),
        },
        Some(ada),
    )
    .expect("begins");
    settle(&mut w, ada, 400);
    let merged = above;
    let parts = w
        .building
        .part_solids
        .get(&merged)
        .expect("the truss has part solids");
    assert!(parts.len() != 1, "two nailed poles are not one board slab");
    assert!(
        w.board_view(merged).is_none(),
        "the truss measures as no single board slab"
    );
}
