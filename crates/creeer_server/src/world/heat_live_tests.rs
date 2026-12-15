//! Live-hook hosted tests (G3.2 live hook): a player-built bellows
//! (board solids, leather bag piece, hollow nozzle piece, hinge
//! joint) formed from matter in the hosted `ServerWorld`, pumped
//! by hand through grab/hold only, routing into a discovered hot
//! site. Staging places matter as the heat tests do (seated solids
//! and items settled by physics); the chamber, its geometry and
//! the routing are never stated — formation measures them.

use super::item_bodies::body_of;
use super::solids::body_for_solid;
use super::tests::world;
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_net::message::{Command, Hold, Target};
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::{FaceSurface, SolidBody, shapes};
use std::f64::consts::PI;

pub(super) const BOARD_L: f64 = 0.75;
pub(super) const BOARD_W: f64 = 0.35;
pub(super) const BOARD_THICK: f64 = 0.025;
/// Pump plan: board angle amplitude (rad). Tip gap L*sin(0.28) = 0.21 m,
/// inside research 2.5's h_tip band (0.15-0.25 m).
pub(super) const THETA_PLAN: f64 = 0.28;
/// Pump cadence: 26 strokes/min (research 2.5, the scene's rhythm).
pub(super) const CYCLE_S: f64 = 60.0 / 26.0;
/// Bag piece: flattened hollow leather block (m), skin wall 3 mm.
pub(super) const BAG_SIZE: DVec3 = DVec3::new(0.65, 0.018, 0.30);
pub(super) const BAG_WALL: f64 = 0.003;
/// Nozzle piece: hollow block tube (m), wall 5 mm: bore 35 x 35 mm.
pub(super) const NOZZLE_SIZE: DVec3 = DVec3::new(0.09, 0.045, 0.045);
pub(super) const NOZZLE_WALL: f64 = 0.005;

pub(super) struct Forge {
    pub(super) ada: EntityId,
    pub(super) slab: EntityId,
    pub(super) crucible: EntityId,
    pub(super) bed: EntityId,
    pub(super) upper: EntityId,
    pub(super) lower: EntityId,
    pub(super) bag: EntityId,
    pub(super) nozzle: EntityId,
    pub(super) hinge: DVec3,
    pub(super) frame: DQuat,
    pub(super) axis: DVec3,
    pub(super) east: DVec3,
    pub(super) north: DVec3,
    pub(super) up: DVec3,
}

fn settle(w: &mut ServerWorld, ada: EntityId, ticks: usize) {
    let input = AvatarInput::default();
    for _ in 0..ticks {
        w.steer(ada, &input);
        w.step();
    }
}

fn densities_of(w: &ServerWorld) -> creeer_sim::items::kit::Densities {
    w.items.densities.clone().expect("densities load")
}

/// One solid-body entity from a box cell at `centre` (the hearth
/// staging pattern), inserted in `solids.bodies`.
fn box_solid(
    w: &mut ServerWorld,
    half: DVec3,
    material: &str,
    density: f64,
    centre: DVec3,
    turn: DQuat,
) -> EntityId {
    let cell = shapes::cell_box(DVec3::ZERO, half, FaceSurface::CutWood).expect("box cell");
    let mut solid = SolidBody::from_cells(vec![cell], material, density, None);
    let shift = solid.recenter();
    let body = body_for_solid(&solid, centre + turn * shift, turn, w.items.densities.as_ref())
        .expect("solid body");
    let id = w.add_unlifted(body);
    w.solids.bodies.insert(id, solid);
    id
}

/// Stages the forge: hearth slab (0.15 x 0.15 m top, the research
/// forge scale) with seated crucible + charcoal bed, and the
/// bellows (two spruce board solids hinged at the slab, leather
/// bag piece between them clamped as sewn, hollow nozzle piece at
/// the hinge clamped as built into the hearth). `joined` puts the
/// hearth at the nozzle; otherwise the hearth stands 1.2 m beyond
/// nozzle reach (the site exists, the join does not).
pub(super) fn stage_forge(joined: bool) -> (ServerWorld, Forge) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    settle(&mut w, ada, 60);
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, centre);
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let x_dir = -east;
    let z = x_dir.cross(up).normalize();
    let frame = DQuat::from_mat3(&DMat3::from_cols(x_dir, up, z)).normalize();
    // Hearth slab.
    let feet = w.ground_under(centre + east * if joined { 1.55 } else { 2.75 });
    let slab_turn = crate::things::upright(feet);
    let slab = box_solid(
        &mut w,
        DVec3::new(0.075, 0.05, 0.075),
        "fired_clay",
        1900.0,
        feet + up * 0.055,
        slab_turn,
    );
    // Built-in hearth stone: clamped so it cannot slide on the slope
    // during the long settles (a free 4 kg slab did exactly that).
    {
        let i = w.index(slab).unwrap();
        w.world.bodies[i]
            .structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
    }
    settle(&mut w, ada, 60);
    let (spos, sturn) = {
        let s = &w.world.bodies[w.index(slab).unwrap()].structure;
        (s.position[0], s.orientation[0])
    };
    let (blo, bhi) = w.solids.bodies[&slab].bounds().expect("slab bounds");
    let bc = (blo + bhi) * 0.5;
    let slab_top = spos + sturn * DVec3::new(bc.x, bhi.y, bc.z);
    // Crucible + bed seated on the slab (settled by physics).
    let d = densities_of(&w);
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut crucible_piece = Piece::solid(
        "fired_clay",
        1900.0,
        Form::Block {
            size: DVec3::splat(0.06),
        },
    );
    crucible_piece.wall = 0.005;
    let crucible_item = Item::Piece(
        crucible_piece,
        vec![Item::Bulk(Bulk::of(bronze, 0.3, 293.15))],
    );
    // Crucible nestled in the bed pocket and bed seated on the slab,
    // both clamped at their seat poses (built-in hearth matter; the
    // cone hull and the crucible box overlap as a buried crucible
    // does, and two clamped bodies cannot eject each other).
    let mut crucible_body = body_of(
        &crucible_item,
        slab_top - east * 0.055 - north * 0.03 + up * 0.03,
        w.items.densities.as_ref(),
    );
    crucible_body
        .structure
        .set_support(0, creeer_physics::structure::Support::Clamped);
    let crucible = w.add_unlifted(crucible_body);
    w.items.bodies.insert(crucible, crucible_item);
    let mut bed_bulk = Bulk::of(charcoal, 0.35, 950.0);
    bed_bulk.grain = 0.03;
    let bed_item = Item::Bulk(bed_bulk);
    // Seat-exact pose: the heap node rests at solver-slop height over
    // the slab top (the seat rule's centre is the heap's bounding
    // centre, half the cone height over its base node).
    let mut bed_body = body_of(
        &bed_item,
        slab_top + east * 0.055 + north * 0.03 + up * 0.025,
        w.items.densities.as_ref(),
    );
    bed_body
        .structure
        .set_support(0, creeer_physics::structure::Support::Clamped);
    let bed = w.add_unlifted(bed_body);
    w.items.bodies.insert(bed, bed_item);
    settle(&mut w, ada, 60);
    // Bellows: hinge at the slab edge (joined) or over the home
    // ground (unjoined arm).
    let hinge = if joined {
        slab_top + east * 0.05 + up * 0.06
    } else {
        w.ground_under(centre + east * 1.55) + up * 0.42
    };
    let lower_c = hinge + x_dir * (BOARD_L / 2.0) - up * (BOARD_THICK / 2.0);
    let lower = box_solid(
        &mut w,
        DVec3::new(BOARD_L / 2.0, BOARD_THICK / 2.0, BOARD_W / 2.0),
        "spruce_c24",
        420.0,
        lower_c,
        frame,
    );
    {
        let i = w.index(lower).unwrap();
        w.world.bodies[i]
            .structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
    }
    let upper_c = hinge + x_dir * (BOARD_L / 2.0) + up * (BOARD_THICK / 2.0);
    let upper = box_solid(
        &mut w,
        DVec3::new(BOARD_L / 2.0, BOARD_THICK / 2.0, BOARD_W / 2.0),
        "spruce_c24",
        420.0,
        upper_c,
        frame,
    );
    // Bag piece between the boards (clamped: sewn to the boards).
    let mut bag_piece = Piece::solid(
        "leather",
        900.0,
        Form::Block { size: BAG_SIZE },
    );
    bag_piece.wall = BAG_WALL;
    let bag_item = Item::Piece(bag_piece, vec![]);
    let mut bag_body = body_of(
        &bag_item,
        hinge + x_dir * 0.35,
        w.items.densities.as_ref(),
    );
    bag_body.structure.orientation[0] = frame;
    bag_body
        .structure
        .set_support(0, creeer_physics::structure::Support::Clamped);
    let bag = w.add_unlifted(bag_body);
    w.items.bodies.insert(bag, bag_item);
    // Nozzle piece at the hinge end (clamped: built into the hearth).
    let mut nozzle_piece = Piece::solid(
        "fired_clay",
        1900.0,
        Form::Block {
            size: NOZZLE_SIZE,
        },
    );
    nozzle_piece.wall = NOZZLE_WALL;
    let nozzle_item = Item::Piece(nozzle_piece, vec![]);
    let nozzle_at = if joined {
        slab_top + east * 0.095 + up * 0.0225
    } else {
        hinge + east * 0.045
    };
    let mut nozzle_body = body_of(&nozzle_item, nozzle_at, w.items.densities.as_ref());
    nozzle_body.structure.orientation[0] = frame;
    nozzle_body
        .structure
        .set_support(0, creeer_physics::structure::Support::Clamped);
    let nozzle = w.add_unlifted(nozzle_body);
    w.items.bodies.insert(nozzle, nozzle_item);
    // The hinge joint between the boards.
    let mut joint = Joint::new(
        &w.world,
        (
            (w.index(lower).unwrap(), 0),
            Some((w.index(upper).unwrap(), 0)),
        ),
        (hinge, z, x_dir),
        JointKind::Hinge { range: None },
    );
    joint.collide = true;
    w.world.join(joint);
    settle(&mut w, ada, 120);
    (
        w,
        Forge {
            ada,
            slab,
            crucible,
            bed,
            upper,
            lower,
            bag,
            nozzle,
            hinge,
            frame,
            axis: z,
            east,
            north,
            up,
        },
    )
}

/// Grabs the free board at its handle station (0.4 L from centre).
pub(super) fn grab_board(w: &mut ServerWorld, f: &Forge) {
    let i = w.index(f.upper).expect("free board");
    let s = &w.world.bodies[i].structure;
    let at = s.position[0] + s.orientation[0] * DVec3::new(0.4 * BOARD_L, BOARD_THICK / 2.0, 0.0);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    w.apply(
        &Command::Grab(Target {
            body: Some(f.upper),
            at,
            seen,
        }),
        Some(f.ada),
    )
    .expect("grab the board handle");
}

/// Steers the held board to plan angle `theta` (the hand's meant pose).
fn steer_theta(w: &mut ServerWorld, f: &Forge, theta: f64) {
    let turn = DQuat::from_axis_angle(f.axis, theta) * f.frame;
    let centre =
        f.hinge + (turn * DVec3::X) * (BOARD_L / 2.0) + (turn * DVec3::Y) * (BOARD_THICK / 2.0);
    let ada_at = w.world.bodies[w.index(f.ada).unwrap()].structure.position[0];
    w.steer(
        f.ada,
        &AvatarInput {
            hold: Some(Hold {
                offset: centre - ada_at,
                turn,
                steady: false,
            }),
            ..AvatarInput::default()
        },
    );
}

/// Books from one pump run (physical outcomes + routing ledgers).
pub(super) struct PumpBooks {
    pub(super) peak_bed_c: f64,
    pub(super) min_fraction_solid: f64,
    pub(super) nozzle_out_mol: f64,
    pub(super) routed_mol: f64,
    pub(super) vented_mol: f64,
    /// Nozzle book at the last routing consumption (the ledger's sum).
    pub(super) last_routed_out_mol: f64,
    pub(super) cycles: usize,
}

/// Grabs the board and pumps `seconds` at the plan cadence (symmetric
/// ease, half-cycle open), tracking bed peak and charge melt.
pub(super) fn pump_for(w: &mut ServerWorld, f: &Forge, seconds: f64) -> PumpBooks {
    grab_board(w, f);
    assert_eq!(w.carried(f.ada), Some(f.upper), "the board is held");
    // Lead-in: hold the board steady where it rests (the rig's settle).
    for _ in 0..90 {
        let iu = w.index(f.upper).unwrap();
        let su = &w.world.bodies[iu].structure;
        let (centre_now, turn_now) = (su.position[0], su.orientation[0]);
        let ada_at = w.world.bodies[w.index(f.ada).unwrap()].structure.position[0];
        w.steer(
            f.ada,
            &AvatarInput {
                hold: Some(Hold {
                    offset: centre_now - ada_at,
                    turn: turn_now,
                    steady: true,
                }),
                ..AvatarInput::default()
            },
        );
        w.step();
    }
    let ease = |x: f64| 0.5 - 0.5 * creeer_math::det::cos(PI * x);
    #[allow(clippy::cast_possible_truncation)]
    let steps = (seconds / DT).round() as usize;
    let mut peak_bed = f64::MIN;
    let mut min_frac = 1.0f64;
    for i in 0..steps {
        #[allow(clippy::cast_precision_loss)]
        let t = i as f64 * DT;
        let phase = t.rem_euclid(CYCLE_S);
        let theta = if phase < CYCLE_S / 2.0 {
            THETA_PLAN * ease(phase / (CYCLE_S / 2.0))
        } else {
            THETA_PLAN * (1.0 - ease((phase - CYCLE_S / 2.0) / (CYCLE_S / 2.0)))
        };
        steer_theta(w, f, theta);
        w.step();
        if let Some(e) = w.hot.entries.first() {
            peak_bed = peak_bed.max(e.site.bed_temperature_k());
            min_frac = min_frac.min(e.site.charge_bulk().phase_fraction_solid);
        }
    }
    // Run to the next hot boundary so the routing ledger has consumed
    // the last window's book before it is read.
    for _ in 0..6 {
        steer_theta(w, f, 0.0);
        w.step();
    }
    let a = w
        .chambers
        .iter()
        .find(|a| a.free_board == f.upper)
        .expect("formed assembly");
    PumpBooks {
        peak_bed_c: peak_bed - 273.15,
        min_fraction_solid: min_frac,
        nozzle_out_mol: a.chamber.nozzle_out_mol,
        routed_mol: a.routed_mol,
        vented_mol: a.vented_mol,
        last_routed_out_mol: a.last_routed_out_mol,
        #[allow(clippy::cast_possible_truncation)]
        cycles: (seconds / CYCLE_S).round() as usize,
    }
}

/// Formation from matter (brief test 1): the staged bellows forms a
/// chamber whose measured geometry is the parts', and taking the
/// nozzle away unforms it (and putting it back re-forms it).
#[test]
fn a_built_bellows_forms_a_chamber_measured_from_its_matter() {
    let (mut w, f) = stage_forge(true);
    settle(&mut w, f.ada, 30);
    assert_eq!(w.hot.entries.len(), 1, "the seated hearth forms its site");
    let a = w
        .chambers
        .iter()
        .find(|a| a.free_board == f.upper)
        .expect("a chamber formed from the built matter");
    assert!(a.formed, "live-formed, not rig-registered");
    assert_eq!(a.nozzle, Some(f.nozzle), "nozzle bound from matter");
    assert_eq!(a.fixed_board, f.lower);
    let g = &a.chamber.geom;
    let skin = BAG_SIZE.x * BAG_SIZE.y * BAG_SIZE.z
        - (BAG_SIZE.x - 2.0 * BAG_WALL) * (BAG_SIZE.y - 2.0 * BAG_WALL) * (BAG_SIZE.z - 2.0 * BAG_WALL);
    println!(
        "formed: L {:.3} stations {:?} nozzle {:.6} m2 inlet {:.6} m2 dead {:.6} m3 vol@0.2 {:.4} m3 shut {:.4} m3",
        g.board_length_m,
        g.stations.iter().map(|s| s.width_m).collect::<Vec<_>>(),
        g.nozzle.area_m2,
        g.inlet.area_m2,
        g.dead_volume_m3,
        g.volume_m3(0.20),
        a.chamber.volume_m3()
    );
    assert!((g.board_length_m - BOARD_L).abs() / BOARD_L < 0.05, "span from the boards");
    for s in &g.stations {
        assert!((s.width_m - BOARD_W).abs() / BOARD_W < 0.05, "station width from the boards");
    }
    assert!((g.nozzle.area_m2 - 0.035 * 0.035).abs() < 1e-12, "bore from the nozzle piece");
    assert!(
        (g.inlet.area_m2 - (BAG_SIZE.y - 2.0 * BAG_WALL) * (BAG_SIZE.z - 2.0 * BAG_WALL)).abs()
            < 1e-12,
        "mouth from the bag piece"
    );
    assert!((g.dead_volume_m3 - skin).abs() < 1e-12, "dead volume is the bag skin");
    let expect_vol = skin + 0.5 * BOARD_W * BOARD_L * 0.20;
    assert!(
        (g.volume_m3(0.20) - expect_vol).abs() / expect_vol < 0.05,
        "wedge volume at 20 cm tip gap {} vs parts {expect_vol}",
        g.volume_m3(0.20)
    );
    assert!(
        (g.volume_per_drive_m2() - 0.5 * BOARD_W * BOARD_L).abs() / (0.5 * BOARD_W * BOARD_L)
            < 0.05,
        "drive coefficient from the outline"
    );
    // Shut volume carries the bag fold (skin + bag-thickness gap).
    let shut = a.chamber.volume_m3();
    assert!(
        (0.004..0.008).contains(&shut),
        "shut volume {shut:.4} m3 (skin + bag gap between the boards)"
    );
    // Taking the bag away unforms; putting it back re-forms. (The
    // bag is the large piece; moving it cannot be confused with the
    // laying of small resting items.)
    let ibag = w.index(f.bag).unwrap();
    let home = w.world.bodies[ibag].structure.position[0];
    w.world.bodies[ibag].structure.position[0] += f.north * 1.5;
    settle(&mut w, f.ada, 2);
    assert!(
        w.chambers.iter().all(|a| !a.formed),
        "no bag between the boards, no chamber"
    );
    let ibag = w.index(f.bag).unwrap();
    w.world.bodies[ibag].structure.position[0] = home;
    settle(&mut w, f.ada, 2);
    assert!(
        w.chambers.iter().any(|a| a.formed && a.nozzle == Some(f.nozzle)),
        "bag back between the boards, chamber re-forms"
    );
    // A nozzle whose bore is gone (solid piece) refuses formation.
    if let Item::Piece(p, _) = w.items.bodies.get_mut(&f.nozzle).expect("nozzle item") {
        p.wall = 0.0;
    }
    settle(&mut w, f.ada, 2);
    assert!(
        w.chambers.iter().all(|a| !a.formed),
        "a solid nozzle piece has no bore: no chamber"
    );
    if let Item::Piece(p, _) = w.items.bodies.get_mut(&f.nozzle).expect("nozzle item") {
        p.wall = NOZZLE_WALL;
    }
    settle(&mut w, f.ada, 2);
    assert!(
        w.chambers.iter().any(|a| a.formed && a.nozzle == Some(f.nozzle)),
        "bore restored, chamber re-forms"
    );
}

/// Unjoined nozzle (brief test 2 negative): the chamber forms and
/// pumps, but its flow vents — the far site keeps its stated (zero)
/// airflow and nothing is routed.
#[test]
fn an_unjoined_nozzle_vents_and_routes_nothing() {
    let (mut w, f) = stage_forge(false);
    settle(&mut w, f.ada, 30);
    assert_eq!(w.hot.entries.len(), 1, "the far hearth still forms its site");
    let books = pump_for(&mut w, &f, CYCLE_S * 6.0);
    println!(
        "unjoined: nozzle {:.3} mol routed {:.3} vented {:.3} bedpeak {:.0} C siteflow {:.2e}",
        books.nozzle_out_mol,
        books.routed_mol,
        books.vented_mol,
        books.peak_bed_c,
        w.hot.entries[0].site.airflow_m3_s()
    );
    assert!(books.nozzle_out_mol > 0.01, "the formed chamber pumped");
    assert_eq!(books.routed_mol, 0.0, "nothing routed without a join");
    assert!(
        books.vented_mol > 0.01,
        "the pumped air vented to ambient, booked"
    );
    assert_eq!(
        w.hot.entries[0].site.airflow_m3_s(),
        0.0,
        "the site kept its stated airflow"
    );
    // Ledger (telescoping consumption): routed + vented == the
    // nozzle book at the last consumption, to 1e-9 relative; the
    // chamber's live book may lead it by the final partial window.
    let total = books.routed_mol + books.vented_mol;
    assert!(
        (total - books.last_routed_out_mol).abs()
            <= 1e-9 * books.last_routed_out_mol.abs().max(1.0),
        "ledger closes: routed+vented {total} vs consumed {}",
        books.last_routed_out_mol
    );
    assert!(
        (books.nozzle_out_mol - books.last_routed_out_mol).abs() < 0.02 * books.cycles as f64,
        "unconsumed tail {} mol within one hot window of pumping",
        books.nozzle_out_mol - books.last_routed_out_mol
    );
}
