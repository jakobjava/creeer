//! A gripped board pumping a chamber through the hands (G3.2 step 5):
//! two ordinary board bodies hinged at the nozzle end (a physics hinge
//! joint, the lower board clamped on its posts), Ada's hands on the free
//! board steered up and down as a player steers them. The chamber's
//! pressure reaction loads the board in the hands path
//! (`world/chamber.rs`); with the nozzle open the strokes deliver air in
//! the researched band, with it sealed the pumping stalls at the grip
//! cap. Geometry is measured from the board solids (rectangular outline
//! stations from the box halves, seam conductance from the leather row
//! through the world's densities).

use super::tests::world;
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_net::message::{Hold, Target};
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_physics::world::shape::Shape;
use creeer_sim::chamber::{ChamberGeom, Station};
use creeer_sim::hearth::Port;
use std::f64::consts::PI;

const L: f64 = 0.75;
const W: f64 = 0.35;
const THICK: f64 = 0.025;
const THETA_MIN: f64 = 0.0;
const THETA_MAX: f64 = 0.13;
const CYCLE_S: f64 = 12.0;
const OPEN_S: f64 = 4.0;

/// The rig: Ada, both boards, the hinge, the registered chamber.
pub(super) struct Rig {
    pub(super) ada: EntityId,
    pub(super) upper: EntityId,
    hinge: DVec3,
    frame: DQuat,
    axis: DVec3,
}

pub(super) fn rig(nozzle_area: f64) -> (ServerWorld, Rig) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    let input = AvatarInput::default();
    for _ in 0..60 {
        w.steer(ada, &input);
        w.step();
    }
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, centre);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    // Board frame: x from the hinge toward the handles (west, at Ada),
    // y up, z the hinge axis.
    let x = -east;
    let z = x.cross(up).normalize();
    let frame = DQuat::from_mat3(&DMat3::from_cols(x, up, z)).normalize();
    let ground = w.ground_under(centre + east * 1.15);
    let hinge = ground + up * 0.50;
    let board = |at: DVec3, turn: DQuat, mass: f64| {
        let mut body = Body::rigid(
            Shape::Box {
                half: DVec3::new(L / 2.0, THICK / 2.0, W / 2.0),
            },
            mass,
            at,
            DT,
        );
        body.structure.orientation[0] = turn;
        body.friction = 0.6;
        body
    };
    // `hinge` is the point on the lower board's top face at its end; the
    // free board's underside meets it there (centrelines a thickness
    // apart at the hinge, inner faces flush — a real board hinge, no
    // interpenetration for the contact to lock).
    let lower_at = hinge + x * (L / 2.0) - up * (THICK / 2.0);
    let mut lower = board(lower_at, frame, 1.6);
    lower
        .structure
        .set_support(0, creeer_physics::structure::Support::Clamped);
    let open_turn = DQuat::from_axis_angle(z, THETA_MAX) * frame;
    let dir_open = open_turn * DVec3::X;
    let upper_at = hinge + dir_open * (L / 2.0) + (open_turn * DVec3::Y) * (THICK / 2.0);
    let upper = board(upper_at, open_turn, 1.6);
    let lower_id = w.add_body(lower, None);
    let upper_id = w.add_body(upper, None);
    let mut joint = Joint::new(
        &w.world,
        (
            (w.index(lower_id).unwrap(), 0),
            Some((w.index(upper_id).unwrap(), 0)),
        ),
        (hinge, z, x),
        JointKind::Hinge { range: None },
    );
    joint.collide = true;
    w.world.join(joint);
    // Let the boards settle to rest shut and enter the near-player
    // history a grab reads (the carry tests wait the same way; two
    // seconds so the free board is truly at rest when registered —
    // registering a still-falling board would book its fall as air).
    for _ in 0..120 {
        w.steer(ada, &input);
        w.step();
    }
    // Measured geometry: rectangular outline stations from the board
    // solids, seam conductance from the leather row in the world's packs.
    let seam_per_m = w
        .items
        .densities
        .as_ref()
        .and_then(|d| d.material("leather"))
        .and_then(|m| m.membrane)
        .expect("the leather row")
        .seam_conductance_per_m;
    let stations: Vec<Station> = (0..5)
        .map(|i| Station {
            along_m: L * i as f64 / 4.0,
            width_m: W,
        })
        .collect();
    // Grip lever measured from the hinge to the grab station: the
    // board's centre is L/2 from the hinge and the grab point sits
    // 0.30 m handle-ward of it (see `grab`), so the lever is
    // L/2 + 0.30 = 0.675 m — drive_ratio/A_eff/hand-work book against
    // the station the hands actually hold. (Step 4's registry will
    // measure the grip station from the built matter.)
    let geom = ChamberGeom::wedge(
        stations,
        L,
        0.675,
        5e-4,
        Port {
            area_m2: nozzle_area,
            discharge_coeff: 0.62,
        },
        Port {
            area_m2: PI * 0.025 * 0.025,
            discharge_coeff: 0.62,
        },
        seam_per_m,
        293.15,
    );
    w.register_chamber(
        upper_id,
        lower_id,
        geom,
        hinge,
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        0.025,
        101_325.0,
    );
    (
        w,
        Rig {
            ada,
            upper: upper_id,
            hinge,
            frame,
            axis: z,
        },
    )
}

/// Grab the free board at its handle end, as a player reaches for it.
fn grab(w: &mut ServerWorld, rig: &Rig) {
    let i = w.index(rig.upper).unwrap();
    let s = &w.world.bodies[i].structure;
    let at = s.position[0] + s.orientation[0] * DVec3::new(0.30, THICK / 2.0, 0.0);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    w.apply(
        &Command::Grab(Target {
            body: Some(rig.upper),
            at,
            seen,
        }),
        Some(rig.ada),
    )
    .expect("grab the handle board");
}

/// Board angle the hand means at time `t` (cosine ease open and shut).
fn theta_at(t: f64) -> f64 {
    let ease = |x: f64| 0.5 - 0.5 * creeer_math::det::cos(PI * x);
    let phase = t.rem_euclid(CYCLE_S);
    if phase < OPEN_S {
        THETA_MIN + (THETA_MAX - THETA_MIN) * ease(phase / OPEN_S)
    } else {
        THETA_MAX + (THETA_MIN - THETA_MAX) * ease((phase - OPEN_S) / (CYCLE_S - OPEN_S))
    }
}

/// One pumped cycle's diagnostic book.
struct CycleDiag {
    litres: f64,
    max_theta: f64,
    omega_crossings: usize,
    /// Cumulative books at this cycle's end (J).
    hand_j: f64,
    bias_j: f64,
    nozzle_j: f64,
    leak_j: f64,
}

/// Pumps `cycles` strokes; returns (per-cycle diagnostics, the smallest
/// booked drive coordinate reached while closing, the largest actual
/// board angle while closing, peak booked pressure, peak grip force).
#[allow(clippy::cast_possible_truncation)]
fn pump(w: &mut ServerWorld, rig: &Rig, cycles: usize) -> (Vec<CycleDiag>, f64, f64, f64, f64) {
    grab(w, rig);
    assert_eq!(w.carried(rig.ada), Some(rig.upper), "the board is held");
    // Lead-in: hold the board steady where it rests for 1.5 s, so the
    // steered plan settles onto it before the first stroke (a steered
    // transition at full plan speed would yank the bag open in a tick
    // and book a suction slam no real hand produces).
    for _ in 0..90 {
        let iu = w.index(rig.upper).unwrap();
        let s = &w.world.bodies[iu].structure;
        let (centre_now, turn_now) = (s.position[0], s.orientation[0]);
        let ada_at = w.world.bodies[w.index(rig.ada).unwrap()].structure.position[0];
        w.steer(
            rig.ada,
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
    let steps = (cycles as f64 * CYCLE_S / DT).round() as usize;
    let mut books = Vec::new();
    let mut at_cycle_start = w.chambers[0].chamber.nozzle_out_mol;
    let mut min_close_u = f64::MAX;
    let mut max_theta_close = 0.0f64;
    let mut peak_p = 0.0f64;
    let mut peak_grip = 0.0f64;
    let mut cycle_max_theta = 0.0f64;
    let mut crossings = 0usize;
    let mut last_sign: i32 = 0;
    for i in 0..steps {
        let t = i as f64 * DT;
        let theta = theta_at(t);
        let turn = DQuat::from_axis_angle(rig.axis, theta) * rig.frame;
        let centre = rig.hinge + (turn * DVec3::X) * (L / 2.0) + (turn * DVec3::Y) * (THICK / 2.0);
        let ada_at = w.world.bodies[w.index(rig.ada).unwrap()].structure.position[0];
        w.steer(
            rig.ada,
            &AvatarInput {
                hold: Some(Hold {
                    offset: centre - ada_at,
                    turn,
                    steady: false,
                }),
                ..AvatarInput::default()
            },
        );
        w.step();
        let iu = w.index(rig.upper).unwrap();
        let su = &w.world.bodies[iu].structure;
        let dir = su.orientation[0] * DVec3::X;
        let theta_actual =
            creeer_math::det::atan2(dir.dot(rig.frame * DVec3::Y), dir.dot(rig.frame * DVec3::X));
        cycle_max_theta = cycle_max_theta.max(theta_actual);
        let omega = su.angular_velocity[0].dot(rig.axis);
        let sign: i32 = if omega > 0.05 {
            1
        } else if omega < -0.05 {
            -1
        } else {
            0
        };
        if sign != 0 {
            if last_sign != 0 && sign != last_sign {
                crossings += 1;
            }
            last_sign = sign;
        }
        let ch = &w.chambers[0].chamber;
        peak_p = peak_p.max(ch.pressure_pa());
        peak_grip = peak_grip.max(ch.grip_force_n().abs());
        if t.rem_euclid(CYCLE_S) >= OPEN_S {
            min_close_u = min_close_u.min(ch.drive_m());
            max_theta_close = max_theta_close.max(theta_actual);
        }
        if (i + 1) % ((CYCLE_S / DT).round() as usize) == 0 {
            books.push(CycleDiag {
                hand_j: ch.hand_work_j,
                bias_j: ch.bias_work_j,
                nozzle_j: ch.nozzle_work_j,
                leak_j: ch.leak_work_j,
                litres: (ch.nozzle_out_mol - at_cycle_start)
                    * creeer_materials::species::R
                    * 293.15
                    / 101_325.0
                    * 1e3,
                max_theta: cycle_max_theta,
                omega_crossings: crossings,
            });
            at_cycle_start = ch.nozzle_out_mol;
            cycle_max_theta = 0.0;
            crossings = 0;
        }
    }
    (books, min_close_u, peak_p, peak_grip, max_theta_close)
}

#[test]
fn a_gripped_board_pumps_air_through_the_tuyere() {
    let nozzle = PI * 0.01 * 0.01;
    let (mut w, rig) = rig(nozzle);
    let (cycles_diag, _min_u, _peak_p, _grip, _mtc) = pump(&mut w, &rig, 3);
    for (i, d) in cycles_diag.iter().enumerate() {
        println!(
            "cycle {i}: delivered {:.1} L, max actual theta {:.3} rad (plan max {:.3}), omega sign crossings {}",
            d.litres, d.max_theta, THETA_MAX, d.omega_crossings
        );
    }
    assert_eq!(cycles_diag.len(), 3);
    // Per-cycle band from the geometry: the board's maximum swept
    // volume at THETA_MAX is 1/2 * W * L * (L*sin(THETA_MAX)) = 12.7 L
    // (rectangular outline, linear gaps); +0.8 L stated tolerance for
    // the 0.5 L dead volume and seam/storage book at the boundaries.
    // No cycle may deliver more air than the board swept.
    // Energy over full cycles (storage returns at boundaries): hand +
    // bias work booked in covers delivered + leak work out, within the
    // stated 5% boundary tolerance (same form as the sim rig book).
    let ch = &w.chambers[0].chamber;
    let churn = ch.hand_work_j + ch.bias_work_j;
    println!(
        "open books: hand+bias {churn:.1} J, nozzle work {:.1} J, leak work {:.1} J",
        ch.nozzle_work_j, ch.leak_work_j
    );
    assert!(
        churn >= ch.nozzle_work_j + ch.leak_work_j - 0.05 * churn.abs() - 0.02,
        "hand+bias work {churn:.2} J < delivered+leak {} J (energy created in the grip path)",
        ch.nozzle_work_j + ch.leak_work_j
    );
    for (i, d) in cycles_diag.iter().enumerate() {
        assert!(
            (5.0..=13.5).contains(&d.litres),
            "cycle {i} delivered {:.1} L outside [5, 13.5] L (max swept 12.7 L + 0.8 tolerance)",
            d.litres
        );
    }
}

#[test]
fn a_sealed_nozzle_stalls_the_gripped_board_at_the_grip_cap() {
    let (mut w, rig) = rig(0.0);
    let (ch0_books, min_close_u, peak_p, peak_grip, max_theta_close) = pump(&mut w, &rig, 2);
    let ch = &w.chambers[0].chamber;
    let delivered = ch.nozzle_out_mol;
    // Stall bound derived in-test: at the one-hand cap the grip can
    // sustain p_cap = (cap * drive_ratio + |bias|) / (dV/du) through
    // A_eff; trapped air compresses isothermally, so from the open
    // volume at THETA_MAX the drive can reach no lower than
    // u_min = (V_open * p_amb/(p_amb+p_cap) - dead) / coeff.
    let g = &ch.geom;
    let coeff = g.volume_per_drive_m2();
    let cap = 0.5 * creeer_sim::carry::STRENGTH;
    let bias_mag = 1.6 * 9.806_65 * 0.5;
    let p_cap = (cap * g.drive_ratio() + bias_mag) / coeff;
    let gaps_open: Vec<f64> = g
        .stations
        .iter()
        .map(|s| (s.along_m * creeer_math::det::sin(THETA_MAX)).max(0.0))
        .collect();
    let v_open = g.volume_from_gaps_m3(&gaps_open);
    let u_min = (v_open * 101_325.0 / (101_325.0 + p_cap) - g.dead_volume_m3) / coeff;
    println!(
        "sealed: p_cap {p_cap:.0} Pa, V_open {:.1} L, u_min {u_min:.3} m; booked drive reached {min_close_u:.3} m while closing, max theta while closing {max_theta_close:.3} rad (plan max {THETA_MAX}), peak gauge {peak_p:.0} Pa, peak grip {peak_grip:.0} N",
        v_open * 1e3
    );
    assert!(delivered.abs() < 1e-12, "a sealed nozzle delivers nothing");
    // Tolerance 0.002 m: a few ticks of plan travel past the stall
    // point at the cycle's peak tip velocity (~0.03 m/s * dt * 4).
    // Energy over the SECOND full cycle (stall-state boundaries, so
    // gas storage returns): hand+bias work covers delivered+leak work
    // within the stated 5% + 0.02 J boundary tolerance.
    let (first, second) = (&ch0_books[0], &ch0_books[1]);
    let churn = (second.hand_j + second.bias_j) - (first.hand_j + first.bias_j);
    let delivered = (second.nozzle_j + second.leak_j) - (first.nozzle_j + first.leak_j);
    println!(
        "sealed books (cycle 2 delta): hand+bias {churn:.1} J vs delivered+leak {delivered:.1} J (totals hand {:.1} J, bias {:.1} J, nozzle {:.1} J, leak {:.1} J)",
        ch.hand_work_j, ch.bias_work_j, ch.nozzle_work_j, ch.leak_work_j
    );
    assert!(
        churn >= delivered - 0.05 * churn.abs() - 0.02,
        "cycle-2 hand+bias work {churn:.2} J < delivered+leak {delivered:.2} J (energy created against the seal)"
    );
    assert!(
        min_close_u >= u_min - 0.002,
        "board pushed to {min_close_u:.3} m, below the isothermal stall bound {u_min:.3} m"
    );
    assert!(
        max_theta_close <= THETA_MAX + 0.02,
        "board flapped to {max_theta_close:.3} rad while closing (plan max {THETA_MAX})"
    );
    assert!(
        peak_grip > 200.0,
        "the grip reached only {peak_grip:.0} N (one-hand cap 287 N)"
    );
}
