//! Live-hook hosted tests, part 2: hand pumping (grab/hold only,
//! Law 6), formation from matter, and routed-flow forge outcomes.
//! No test states an airflow; the site is fed only by booked
//! chamber moles through the join.

use super::heat_live_tests::{
    BAG_SIZE, BAG_WALL, BOARD_L, BOARD_THICK, BOARD_W, CYCLE_S, Forge, NOZZLE_SIZE, NOZZLE_WALL,
    OPEN_FRAC, THETA_PLAN, settle, stage_forge, stage_forge_reservoir,
};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{Command, Hold, Target};
use creeer_sim::items::Item;
use std::f64::consts::PI;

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

pub(super) fn steer_theta(w: &mut ServerWorld, f: &Forge, theta: f64) {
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
/// `routed_mol`/`vented_mol`/`last_routed_out_mol` belong to the
/// assembly feeding the site (the reservoir stage when linked,
/// else the pump); `nozzle_out_mol` is the pump chamber's book and
/// `transfer_in_mol` the reservoir's intake book (0 unlinked).
pub(super) struct PumpBooks {
    pub(super) peak_bed_c: f64,
    pub(super) peak_bed_s: f64,
    pub(super) min_fraction_solid: f64,
    pub(super) melt_s: f64,
    pub(super) max_theta_actual: f64,
    /// Peak 0.1 s-window nozzle flow of the feeding assembly (L/min).
    pub(super) max_qwin_l_min: f64,
    pub(super) nozzle_out_mol: f64,
    pub(super) routed_mol: f64,
    pub(super) vented_mol: f64,
    pub(super) last_routed_out_mol: f64,
    pub(super) transfer_in_mol: f64,
    /// Moles the inlet flap held back from the reservoir (mol, ≥0).
    pub(super) flap_held_mol: f64,
    #[allow(dead_code)]
    pub(super) cycles: usize,
}

/// Grabs the pump board and pumps `seconds` at the plan cadence
/// (quick lift, slow squeeze), tracking bed peak/melt times.
pub(super) fn pump_for(w: &mut ServerWorld, f: &Forge, seconds: f64) -> PumpBooks {
    pump_for_theta(w, f, seconds, THETA_PLAN, OPEN_FRAC)
}

pub(super) fn pump_for_theta(
    w: &mut ServerWorld,
    f: &Forge,
    seconds: f64,
    theta_plan: f64,
    open_frac: f64,
) -> PumpBooks {
    grab_board(w, f);
    assert_eq!(w.carried(f.ada), Some(f.upper), "the board is held");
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
    // Feeding assembly: the transfer target when linked, else the pump.
    let feed_free = w
        .chambers
        .iter()
        .find(|a| a.free_board == f.upper)
        .and_then(|a| a.transfer_target)
        .unwrap_or(f.upper);
    let ease = |x: f64| 0.5 - 0.5 * creeer_math::det::cos(PI * x);
    #[allow(clippy::cast_possible_truncation)]
    let steps = (seconds / DT).round() as usize;
    let mut peak_bed = f64::MIN;
    let mut peak_bed_s = 0.0f64;
    let mut min_frac = 1.0f64;
    let mut melt_s = f64::INFINITY;
    let mut max_theta = 0.0f64;
    let mut win_prev = w
        .chambers
        .iter()
        .find(|a| a.free_board == feed_free)
        .map_or(0.0, |a| a.chamber.nozzle_out_mol);
    let mut max_qwin = 0.0f64;
    for i in 0..steps {
        #[allow(clippy::cast_precision_loss)]
        let t = i as f64 * DT;
        let phase = t.rem_euclid(CYCLE_S);
        let open_s = CYCLE_S * open_frac;
        let theta = if phase < open_s {
            theta_plan * ease(phase / open_s)
        } else {
            theta_plan * (1.0 - ease((phase - open_s) / (CYCLE_S - open_s)))
        };
        steer_theta(w, f, theta);
        w.step();
        {
            let iu = w.index(f.upper).expect("free board");
            let su = &w.world.bodies[iu].structure;
            let dir = su.orientation[0] * DVec3::X;
            let actual = creeer_math::det::atan2(
                dir.dot(f.frame * DVec3::Y),
                dir.dot(f.frame * DVec3::X),
            );
            max_theta = max_theta.max(actual);
        }
        if i % 6 == 0 {
            if let Some(a) = w.chambers.iter().find(|a| a.free_board == feed_free) {
                let win = (a.chamber.nozzle_out_mol - win_prev)
                    * creeer_materials::species::R
                    * 293.15
                    / 101_325.0
                    / 0.1
                    * 1e3
                    * 60.0;
                max_qwin = max_qwin.max(win);
                win_prev = a.chamber.nozzle_out_mol;
            }
            if let Some(e) = w.hot.entries.first() {
                if e.site.bed_temperature_k() > peak_bed {
                    peak_bed = e.site.bed_temperature_k();
                    peak_bed_s = t;
                }
                let frac = e.site.charge_bulk().phase_fraction_solid;
                if frac < min_frac {
                    min_frac = frac;
                }
                if frac < 1.0 && melt_s.is_infinite() {
                    melt_s = t;
                }
            }
        }
    }
    // Run to a hot boundary so the routing ledger has consumed the
    // last window's book before it is read.
    for _ in 0..6 {
        steer_theta(w, f, 0.0);
        w.step();
    }
    let pump = w
        .chambers
        .iter()
        .find(|a| a.free_board == f.upper)
        .expect("pump assembly");
    let feed = w
        .chambers
        .iter()
        .find(|a| a.free_board == feed_free)
        .expect("feeding assembly");
    PumpBooks {
        peak_bed_c: peak_bed - 273.15,
        peak_bed_s,
        min_fraction_solid: min_frac,
        melt_s,
        max_theta_actual: max_theta,
        max_qwin_l_min: max_qwin,
        nozzle_out_mol: pump.chamber.nozzle_out_mol,
        routed_mol: feed.routed_mol,
        vented_mol: feed.vented_mol,
        last_routed_out_mol: feed.last_routed_out_mol,
        transfer_in_mol: feed.chamber.transfer_in_mol,
        flap_held_mol: -pump.chamber.transfer_in_mol,
        #[allow(clippy::cast_possible_truncation)]
        cycles: (seconds / CYCLE_S).round() as usize,
    }
}

/// Formation from matter (brief test 1): the staged bellows forms a
/// chamber whose measured geometry is the parts', and taking the
/// bag away (or boring the nozzle solid) unforms it.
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
        "formed: L {:.3} stations {:?} nozzle {:.6} m2 inlet {:.6} m2 dead {:.6} m3 vol@0.2 {:.4} m3 shut {:.4} m3 load {:.1} kg",
        g.board_length_m,
        g.stations.iter().map(|s| s.width_m).collect::<Vec<_>>(),
        g.nozzle.area_m2,
        g.inlet.area_m2,
        g.dead_volume_m3,
        g.volume_m3(0.20),
        a.chamber.volume_m3(),
        a.load_mass_kg
    );
    assert!((g.board_length_m - BOARD_L).abs() / BOARD_L < 0.05, "span from the boards");
    for s in &g.stations {
        assert!((s.width_m - BOARD_W).abs() / BOARD_W < 0.05, "station width from the boards");
    }
    assert!(
        (g.nozzle.area_m2
            - (NOZZLE_SIZE.x - 2.0 * NOZZLE_WALL) * (NOZZLE_SIZE.z - 2.0 * NOZZLE_WALL))
            .abs()
            < 1e-12,
        "bore from the nozzle piece"
    );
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
    let shut = a.chamber.volume_m3();
    assert!(
        (0.0005..0.003).contains(&shut),
        "shut volume {shut:.4} m3 (dead volume; bag hangs under the fixed board)"
    );
    // Hold the nozzle piece by hand through the unform checks (a
    // resting small piece would otherwise be laid once unformed,
    // as loose matter is; held matter stays a body).
    {
        let inz = w.index(f.nozzle).unwrap();
        let at = w.world.bodies[inz].structure.position[0];
        #[allow(clippy::cast_precision_loss)]
        let seen = w.tick as f64;
        w.apply(
            &Command::Grab(Target {
                body: Some(f.nozzle),
                at,
                seen,
            }),
            Some(f.ada),
        )
        .expect("grab the nozzle piece");
        assert_eq!(w.carried(f.ada), Some(f.nozzle), "nozzle in hand");
    }
    // Taking the bag away unforms; putting it back re-forms.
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
    w.apply(&Command::Drop, Some(f.ada)).expect("let go of the nozzle");
}

/// Unjoined nozzle (brief test 2 negative): the chamber forms and
/// pumps, but its flow vents — the far site keeps its stated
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
    assert!(books.vented_mol > 0.01, "the pumped air vented to ambient, booked");
    assert_eq!(w.hot.entries[0].site.airflow_m3_s(), 0.0, "the site kept its stated airflow");
    let total = books.routed_mol + books.vented_mol;
    assert!(
        (total - books.last_routed_out_mol).abs()
            <= 1e-9 * books.last_routed_out_mol.abs().max(1.0),
        "ledger closes: routed+vented {total} vs consumed {}",
        books.last_routed_out_mol
    );
}

/// Hand-pump routing through the reservoir (brief tests 2+4):
/// pump moles transfer into the weighted reservoir, whose steady
/// outflow routes into the joined site (ledger exact), and the
/// bed peaks in the step-3 band.
#[test]
fn hand_pumping_through_the_reservoir_routes_to_the_forge_band() {
    let (mut w, f) = stage_forge_reservoir();
    settle(&mut w, f.ada, 30);
    assert_eq!(w.hot.entries.len(), 1, "the seated hearth forms its site");
    assert_eq!(w.chambers.iter().filter(|a| a.formed).count(), 2, "pump + reservoir formed");
    let books = pump_for(&mut w, &f, 240.0);
    let mean_l_min = books.routed_mol * creeer_materials::species::R * 293.15 / 101_325.0 * 1e3
        / 240.0
        * 60.0;
    let res = w
        .chambers
        .iter()
        .find(|a| a.free_board == f.res_upper.unwrap())
        .expect("reservoir assembly");
    println!(
        "reservoir pump 240s: peak bed {:.0} C@{:.0}s, routed {:.3} mol ({mean_l_min:.0} L/min mean, peakwin {:.0}), vented {:.2e}, pump nozzle {:.3} transfer {:.3} flapheld {:.3}, minfrac {:.3} melt@{:.0}s res[drive {:.3} m pressure {:.0} Pa moles {:.2} load {:.1} kg flap {:?}]",
        books.peak_bed_c, books.peak_bed_s, books.routed_mol, books.max_qwin_l_min,
        books.vented_mol, books.nozzle_out_mol, books.transfer_in_mol, books.flap_held_mol,
        books.min_fraction_solid, books.melt_s,
        res.chamber.drive_m(), res.chamber.pressure_pa(), res.chamber.moles(),
        res.load_mass_kg,
        w.chambers.iter().find(|a| a.free_board == f.upper).and_then(|a| a.flap)
    );
    let total = books.routed_mol + books.vented_mol;
    assert!(
        (total - books.last_routed_out_mol).abs()
            <= 1e-9 * books.last_routed_out_mol.abs().max(1.0),
        "routed ledger closes: {total} vs consumed {}",
        books.last_routed_out_mol
    );
    assert!(
        (books.transfer_in_mol - books.flap_held_mol - books.nozzle_out_mol).abs()
            <= 1e-9 * books.nozzle_out_mol.abs().max(1.0),
        "transfer ledger closes: reservoir in {} minus flap-held {} vs pump net out {}",
        books.transfer_in_mol,
        books.flap_held_mol,
        books.nozzle_out_mol
    );
    assert!(books.vented_mol.abs() < 1e-9, "nothing vented (got {})", books.vented_mol);
    assert!(
        books.routed_mol <= books.transfer_in_mol + 0.1,
        "no minted air: routed {} vs transferred {}",
        books.routed_mol,
        books.transfer_in_mol
    );
    assert!(
        (1050.0..=1350.0).contains(&books.peak_bed_c),
        "bed peaked at {:.0} C, outside the step-3 band [1050, 1350]",
        books.peak_bed_c
    );
    assert_eq!(
        w.hot.entries[0].site.airflow_m3_s(),
        0.0,
        "the persisted airflow stays the unjoined default"
    );
}

/// Forge acceptance (brief test 4, the headline): player-built
/// hearth + bellows + reservoir + crucible charge, hand-pumped
/// only, reaches melt in the hosted world.
#[test]
fn a_hand_pumped_forge_melts_its_crucible_charge() {
    let (mut w, f) = stage_forge_reservoir();
    settle(&mut w, f.ada, 30);
    let books = pump_for(&mut w, &f, 240.0);
    let charge = w.hot.entries[0].site.charge_bulk();
    println!(
        "forge: peak bed {:.0} C@{:.0}s, min solid fraction {:.3} melt@{:.0}s, charge now {:.0} K frac {:.3}",
        books.peak_bed_c, books.peak_bed_s, books.min_fraction_solid, books.melt_s,
        charge.temperature, charge.phase_fraction_solid
    );
    assert!(
        books.min_fraction_solid < 1.0,
        "charge reached melt (liquid fraction > 0): min solid fraction {}",
        books.min_fraction_solid
    );
    assert!(
        books.peak_bed_c >= 1050.0,
        "bed reached the liquidus band (peak {:.0} C)",
        books.peak_bed_c
    );
}
