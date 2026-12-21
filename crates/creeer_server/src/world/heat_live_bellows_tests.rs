
//! Player-hinged bellows end to end (G3.2 forge-bellows): two wooden boards
//! fastened by the player with a bast hinge form a live chamber with a leather
//! bag and a hollow nozzle, pump by hand, and unform when the bag or nozzle
//! goes. No activity names; only player commands and matter.

use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::message::{AvatarInput, Command, Hold, Target};
use creeer_sim::items::{Form, Item, Piece};

const PLANK_L: f64 = 1.2;
const PLANK_W: f64 = 0.15;
const PLANK_T: f64 = 0.05;

fn plank() -> Item {
    Item::Piece(
        Piece::solid("spruce_green", 800.0, Form::Block { size: DVec3::new(PLANK_L, PLANK_W, PLANK_T) }),
        Vec::new(),
    )
}

fn bag_item() -> Item {
    let mut p = Piece::solid("leather", 900.0, Form::Block { size: DVec3::new(0.40, 0.004, 0.34) });
    p.wall = 0.001;
    Item::Piece(p, Vec::new())
}

fn nozzle_item(wall: f64) -> Item {
    let mut p = Piece::solid("fired_clay", 1900.0, Form::Block { size: DVec3::new(0.05, 0.40, 0.006) });
    p.wall = wall;
    Item::Piece(p, Vec::new())
}

fn settle(w: &mut ServerWorld, ada: EntityId, n: u32) {
    for _ in 0..n {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
}

/// Two boards side by side, the second shifted along the first so their
/// contact strip sits west of both centroids; fastened by the player.
fn stage_hinged(fasten: bool) -> (ServerWorld, EntityId, EntityId, EntityId, DVec3) {
    let mut w = super::tests::world();
    w.creative = true;
    let ada = w.avatar_of("ada");
    settle(&mut w, ada, 60);
    let me = super::building_tests::centre(&w, ada);
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let north = up.cross(east);
    let ground = w.ground_under(me + east * 1.2);
    let lie = DQuat::from_mat3(&DMat3::from_cols(east, north, up));
    let a = w.add_item(plank(), ground + up * 0.025, true);
    let b = w.add_item(plank(), ground + up * 0.025 + north * PLANK_W + east * 0.3, false);
    for id in [a, b] {
        let i = w.index(id).expect("there");
        w.world.bodies[i].structure.orientation[0] = lie;
    }
    settle(&mut w, ada, 120);
    let ia = w.index(a).unwrap();
    let ib = w.index(b).unwrap();
    let touches: Vec<_> = w
        .world
        .touching(ib, 0.05)
        .into_iter()
        .filter(|t| t.other.is_some_and(|(j, _)| j == ia))
        .collect();
    let west = touches
        .iter()
        .map(|t| t.point)
        .min_by(|x, y| x.dot(east).total_cmp(&y.dot(east)))
        .unwrap();
    if fasten {
        let target = Target { body: Some(b), at: west, seen: w.tick as f64 };
        w.apply(&Command::Fasten { target, fastener: "bast_hinge".into() }, Some(ada))
            .expect("fasten begins");
        settle(&mut w, ada, 1600);
    }
    let _ = w.take_notes();
    (w, ada, a, b, east)
}

/// The hinged pair clamped ready for matter, with a leather bag and hollow
/// nozzle placed at the hinge end touching both boards; returns ids and the
/// hinge line (point, axis) in world coordinates.
fn stage_matter(w: &mut ServerWorld, ada: EntityId, a: EntityId, b: EntityId, nozzle_wall: f64) -> (EntityId, EntityId, DVec3, DVec3) {
    let ia = w.index(a).unwrap();
    let ib = w.index(b).unwrap();
    let jj = w
        .world
        .joints()
        .iter()
        .find(|j| matches!(j.kind, creeer_physics::world::joint::Kind::Hinge { .. }))
        .expect("the hinge");
    let hinge = w.world.bodies[jj.a.0].structure.position[jj.a.1]
        + w.world.bodies[jj.a.0].structure.orientation[jj.a.1] * jj.at_a;
    let axis = w.world.bodies[jj.a.0].structure.orientation[jj.a.1] * jj.frame_a * DVec3::X;
    let up = character::plumb(&w.world, w.world.bodies[ia].structure.position[0]);
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(character::plumb(&w.world, me));
    let north = up.cross(east);
    w.world.bodies[ia].structure.set_support(0, creeer_physics::structure::Support::Clamped);
    w.world.bodies[ia].wake();
    for k in 0..w.world.bodies[ib].structure.node_count() {
        w.world.bodies[ib].structure.set_support(k, creeer_physics::structure::Support::Pinned);
    }
    let bagbody = super::item_bodies::body_of(
        &bag_item(),
        hinge + east * 0.05 + north * 0.0 + up * 0.025,
        w.items.densities.as_ref(),
    );
    let bag = w.add_unlifted(bagbody);
    {
        let iq = w.index(bag).unwrap();
        w.world.bodies[iq].structure.orientation[0] =
            DQuat::from_mat3(&DMat3::from_cols(east, north, up)).normalize();
        super::heat_live_tests::clamp_body(w, bag);
    }
    w.items.bodies.insert(bag, bag_item());
    let nozzle_item = nozzle_item(nozzle_wall);
    let nbody = super::item_bodies::body_of(
        &nozzle_item,
        hinge + east * 0.05 + north * 0.0 + up * 0.025,
        w.items.densities.as_ref(),
    );
    let nozzle = w.add_unlifted(nbody);
    {
        let iq = w.index(nozzle).unwrap();
        w.world.bodies[iq].structure.orientation[0] =
            DQuat::from_mat3(&DMat3::from_cols(east, up, north)).normalize();
        super::heat_live_tests::clamp_body(w, nozzle);
    }
    w.items.bodies.insert(nozzle, nozzle_item);
    for iwq in [ia, ib, w.index(bag).unwrap(), w.index(nozzle).unwrap()] {
        w.world.bodies[iwq].wake();
    }
    (bag, nozzle, hinge, axis)
}

#[test]
fn hinged_built_boards_form_a_live_chamber_and_pump() {
    let (mut w, ada, a, b, east) = stage_hinged(true);
    let (bag, nozzle, hinge, axis) = stage_matter(&mut w, ada, a, b, 0.002);
    settle(&mut w, ada, 60);
    let asm = w
        .chambers
        .iter()
        .find(|c| c.formed)
        .expect("a live chamber formed from the hinged boards");
    assert_eq!(asm.nozzle, Some(nozzle), "nozzle bound from matter");
    assert_eq!(asm.bag, Some(bag), "bag bound from matter");
    let free = asm.free_board;
    let before = asm.chamber.nozzle_out_mol;
    {
        let iq = w.index(free).unwrap();
        for k in 0..w.world.bodies[iq].structure.node_count() {
            w.world.bodies[iq].structure.set_support(k, creeer_physics::structure::Support::Free);
        }
        w.world.bodies[iq].wake();
    }
    let iq = w.index(free).unwrap();
    let s0 = w.world.bodies[iq].structure.clone();
    let (p0, q0) = (s0.position[0], s0.orientation[0]);
    let t0 = Target { body: Some(free), at: p0, seen: w.tick as f64 };
    w.apply(&Command::Grab(t0), Some(ada)).expect("grab the free board");
    let steps = 180u32;
    for t in 0..steps {
        let r = DQuat::from_axis_angle(axis, -0.3 * f64::from(t.min(120)) / 120.0);
        let want = hinge + r * (p0 - hinge);
        let adaat = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        w.steer(
            ada,
            &AvatarInput {
                hold: Some(Hold { offset: want - adaat, turn: r * q0, steady: false }),
                ..AvatarInput::default()
            },
        );
        w.step();
    }
    let after = w
        .chambers
        .iter()
        .find(|c| c.free_board == free)
        .map(|c| c.chamber.nozzle_out_mol)
        .expect("assembly stands");
    assert!(after > before, "the pump swept air out the nozzle");
    let dt_s = f64::from(steps) * DT;
    let flow_m3_s = (after - before) * creeer_materials::species::R * 293.15 / 101_325.0 / dt_s;
    assert!(flow_m3_s > 0.0, "measured nozzle flow {flow_m3_s} m3/s");
    let _ = (bag, east);
}

#[test]
fn unhinged_boards_do_not_form_a_chamber() {
    let (mut w, ada, a, _b, _east) = stage_hinged(false);
    let up = character::plumb(&w.world, w.world.bodies[w.index(a).unwrap()].structure.position[0]);
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let (e2, _) = creeer_terrain::geology::deposits::tangent_frame(character::plumb(&w.world, me));
    let north = up.cross(e2);
    let bagbody = super::item_bodies::body_of(&bag_item(), w.world.bodies[w.index(a).unwrap()].structure.position[0] + e2 * 0.05 + north * 0.0 + up * 0.025, w.items.densities.as_ref());
    let bag = w.add_unlifted(bagbody);
    w.items.bodies.insert(bag, bag_item());
    let nitem = nozzle_item(0.002);
    let nbody = super::item_bodies::body_of(&nitem, w.world.bodies[w.index(a).unwrap()].structure.position[0] + e2 * 0.05 + north * 0.0 + up * 0.025, w.items.densities.as_ref());
    let nozzle = w.add_unlifted(nbody);
    w.items.bodies.insert(nozzle, nitem);
    settle(&mut w, ada, 60);
    assert!(
        w.chambers.iter().all(|c| !c.formed),
        "unhinged boards form no chamber"
    );
}

#[test]
fn removing_the_bag_or_nozzle_unforms_the_chamber() {
    let (mut w, ada, a, b, _east) = stage_hinged(true);
    let up = character::plumb(&w.world, w.world.bodies[w.index(a).unwrap()].structure.position[0]);
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let (e2, _) = creeer_terrain::geology::deposits::tangent_frame(character::plumb(&w.world, me));
    let north = up.cross(e2);
    let (bag, nozzle, _h, _ax) = stage_matter(&mut w, ada, a, b, 0.002);
    settle(&mut w, ada, 60);
    assert!(
        w.chambers.iter().any(|c| c.formed),
        "chamber forms before the removals"
    );
    let ibag = w.index(bag).unwrap();
    let home = w.world.bodies[ibag].structure.position[0];
    w.world.bodies[ibag].structure.position[0] += north * 1.5;
    settle(&mut w, ada, 10);
    assert!(
        w.chambers.iter().all(|c| !c.formed),
        "bag gone: no chamber"
    );
    w.world.bodies[ibag].structure.position[0] = home;
    settle(&mut w, ada, 10);
    assert!(
        w.chambers.iter().any(|c| c.formed),
        "bag back: chamber re-forms"
    );
    let inoz = w.index(nozzle).unwrap();
    let nhome = w.world.bodies[inoz].structure.position[0];
    w.world.bodies[inoz].structure.position[0] += north * 1.5;
    settle(&mut w, ada, 10);
    assert!(
        w.chambers.iter().all(|c| !c.formed),
        "nozzle gone: no chamber"
    );
    w.world.bodies[inoz].structure.position[0] = nhome;
    settle(&mut w, ada, 10);
    assert!(
        w.chambers.iter().any(|c| c.formed),
        "nozzle back: chamber re-forms"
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
    let pole = || Item::Piece(
        Piece::solid("spruce_green", 800.0, Form::Rod { radius: 0.025, length: 1.6 }),
        Vec::new(),
    );
    let below = w.add_item(pole(), ground + up * 0.03, true);
    let above = w.add_item(pole(), ground + up * 0.09, true);
    {
        let i = w.index(above).unwrap();
        let s = &mut w.world.bodies[i].structure;
        s.orientation[0] = DQuat::from_axis_angle(up, std::f64::consts::FRAC_PI_2) * s.orientation[0];
    }
    settle(&mut w, ada, 90);
    let j = w.index(above).unwrap();
    let touch = w
        .world
        .touching(j, 0.005)
        .into_iter()
        .find(|t| t.other.is_some_and(|(k, _)| k == w.index(below).unwrap()))
        .expect("they cross");
    let target = Target { body: Some(above), at: touch.point, seen: w.tick as f64 };
    w.apply(&Command::Fasten { target, fastener: "nail_100".into() }, Some(ada))
        .expect("begins");
    settle(&mut w, ada, 400);
    let merged = above;
    assert!(
        w.building.part_solids.get(&merged).map_or(true, |p| p.len() != 1),
        "two nailed poles are not one board slab"
    );
}
