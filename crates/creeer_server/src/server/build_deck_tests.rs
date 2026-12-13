//! The footbridge's deck built by hand at the bridge site (ADR-0039 site + ADR-0036 direct
//! spatial hold): three 3 m stringers carried to the rim, extended out over the 2.3 m gully on
//! edge, lowered onto both banks and released cleanly; then deck boards carried across, rested on
//! the stringers, and nailed at every crossing (two nails each).

use super::builder::{Builder, looking};
use crate::world::site::{OUT, WIDTH};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::link::Conditions;
use creeer_net::message::Command;

const SHORT_OF_RIM: f64 = 0.55;
const FIRST_BOARD: f64 = OUT - 1.375;
const BOARD_EVERY: f64 = 0.25;
const STRINGER: f64 = 0.15;
const BOARD: f64 = 0.05;
const BESIDE: f64 = 0.05;

impl Builder {
    /// Walks to `to` carrying what is held comfortably in front of the chest, then turns to face
    /// `facing`.
    fn carry_held(&mut self, to: DVec3, facing: DVec3) {
        let mut prev_heading: Option<DVec3> = None;
        for _ in 0..900 {
            let me = (self.game.clients[0].0.avatar()).map_or(self.game.avatar(0), |a| a.position);
            let way = (to - me).reject_from(self.up);
            if way.length() < 0.15 {
                break;
            }
            let speed = (way.length() * 2.0).clamp(0.5, 3.0);
            let fwd = way.normalize();
            if let Some(prev) = prev_heading {
                let angle = prev.angle_between(fwd) * self.up.dot(prev.cross(fwd)).signum();
                self.orient = (DQuat::from_axis_angle(self.up, angle) * self.orient).normalize();
            }
            prev_heading = Some(fwd);
            self.hold_in_view(looking(fwd, self.up), fwd * speed, 1);
        }
        if let Some(prev) = prev_heading {
            let angle = prev.angle_between(facing) * self.up.dot(prev.cross(facing)).signum();
            self.orient = (DQuat::from_axis_angle(self.up, angle) * self.orient).normalize();
        }
        self.hold_in_view(looking(facing, self.up), DVec3::ZERO, 60);
    }
}

type Built = (Vec<(f64, f64)>, Vec<f64>, Vec<String>);

fn deck(link: Option<Conditions>, boards: usize) -> Built {
    let (mut b, site) = Builder::at_site(link);
    let (up, across) = (b.up, site.across);
    let at = |b: &Builder, x: f64, y: f64| b.game.server.world.ground_under(site.at(x, y));
    let rim = OUT - 0.5 * WIDTH;
    let mut told = Vec::new();
    let stringers: Vec<EntityId> = (0..3).filter_map(|k| site.item("stringer", k)).collect();
    for (id, y) in stringers.iter().zip([0.0, -0.4, 0.4]) {
        b.step_towards(b.centre(*id) - site.along * 1.0, 0.3);
        b.take(*id);
        b.dist = 1.6;
        // Lift clear of neighbouring stringers, carry to the near bank, align across the gully.
        b.carry_held(at(&b, rim - 1.6, y), across);
        b.carry_held(at(&b, rim - SHORT_OF_RIM, y), across);
        b.align_long_to(across);
        // Push out directly over the gully centre and lower cleanly onto both banks!
        let banks_mid = 0.5 * (at(&b, OUT - 1.35, y) + at(&b, OUT + 1.35, y));
        // Each hold stops once the stringer is there and across (the counts are the old fixed
        // ones, as caps; the angle is far inside the asserted 10° edge error).
        let aligned = |b: &Builder, at: DVec3, tol: f64| {
            let w = &b.game.server.world;
            let q = w.world.bodies[w.index(*id).expect("there")]
                .structure
                .orientation[0];
            b.settled_at(*id, at, tol) && (q * DVec3::X).dot(across).abs() > 0.998
        };
        let held = banks_mid + up * 0.35;
        b.hold_centre_until(held, DVec3::ZERO, 90, |b| aligned(b, held, 0.03));
        let lowered = banks_mid + up * 0.06;
        b.hold_centre_until(lowered, DVec3::ZERO, 120, |b| aligned(b, lowered, 0.02));
        b.game.clients[0].0.command(Command::Drop);
        b.game.run(120, super::still);
        told.push(format!("{:?}", b.told()));
    }
    let ends = |b: &Builder, id: EntityId| {
        let w = &b.game.server.world;
        let s = &w.world.bodies[w.index(id).expect("there")].structure;
        let (p, q) = (s.position[0], s.orientation[0]);
        let over = |e: DVec3| (e - w.ground_under(e)).dot(up);
        let lowest = over(p - q * DVec3::X * 1.5).min(over(p + q * DVec3::X * 1.5));
        let edge = creeer_math::det::acos((q * DVec3::Y).dot(up).abs().min(1.0)).to_degrees();
        (lowest, edge)
    };
    let laid: Vec<(f64, f64)> = stringers.iter().map(|id| ends(&b, *id)).collect();
    for id in &stringers {
        let c = b.centre(*id) - site.stand;
        eprintln!(
            "stringer {id:?}: middle {:.2} E {:.2} N; {:?}",
            c.dot(across),
            c.dot(site.along),
            ends(&b, *id)
        );
    }
    let lines: Vec<DVec3> = stringers.iter().map(|id| b.centre(*id)).collect();
    let mut deck = None;
    for k in 0..boards {
        let Some(id) = site.item("deck board", 11 - k) else {
            continue;
        };
        b.step_towards(b.centre(id) + across * 0.9, 0.3);
        b.take(id);
        b.dist = 1.1;
        #[allow(clippy::cast_precision_loss)]
        let x = FIRST_BOARD + BOARD_EVERY * k as f64;
        let stand = (x - 0.8).min(rim - SHORT_OF_RIM);
        b.carry_held(at(&b, stand - 1.2, 0.0), across);
        b.carry_held(at(&b, stand, 0.0), across);
        b.align_long_to(site.along);
        // Level the board flat to the deck plane (clearing any riverbank roll from the pile).
        let face = (b.orient * DVec3::Y)
            .reject_from(site.along)
            .normalize_or(up);
        let flat = if face.dot(up) < 0.0 { -up } else { up };
        b.orient = (DQuat::from_rotation_arc(face, flat) * b.orient).normalize();
        let top = |c: DVec3, x: f64| {
            let off = (site.at(x, 0.0) - c).reject_from(up).dot(across);
            c + across * off + up * (0.5 * STRINGER)
        };
        let target_mid = top(lines[0], x);
        // Hover gently above the stringers, then lower straight onto them (contact-compliant!).
        // Each hold stops once the board is there, flat and along (the counts are the old
        // fixed ones, as caps).
        let placed = |b: &Builder, at: DVec3, tol: f64| {
            let w = &b.game.server.world;
            let q = w.world.bodies[w.index(id).expect("there")]
                .structure
                .orientation[0];
            b.settled_at(id, at, tol)
                && (q * DVec3::X).dot(site.along).abs() > 0.998
                && (q * DVec3::Y).dot(up).abs() > 0.998
        };
        let hovered = target_mid + up * 0.2;
        b.hold_centre_until(hovered, DVec3::ZERO, 60, |b| placed(b, hovered, 0.02));
        let lowered = target_mid + up * 0.02;
        b.hold_centre_until(lowered, DVec3::ZERO, 120, |b| placed(b, lowered, 0.015));
        for c in &lines {
            for along in [0.0, BESIDE] {
                let at = top(*c, x + along) + up * BOARD;
                b.nail_at(at, &[id]);
                b.hold_centre(target_mid + up * 0.02, DVec3::ZERO, 150);
                told.push(format!("{:?}", b.told()));
            }
        }
        b.game.clients[0].0.command(Command::Drop);
        b.game.run(60, super::still);
        deck = Some(id);
    }
    let w = &b.game.server.world;
    let joints = deck.and_then(|id| w.index(id)).map_or(Vec::new(), |i| {
        let s = &w.world.bodies[i].structure;
        (0..s.element_count())
            .filter_map(|e| s.joint_withdrawal(e))
            .collect()
    });
    (laid, joints, told)
}

#[test]
fn the_deck_is_built_by_hand_at_the_site() {
    let (laid, joints, told) = deck(None, 2);
    eprintln!("lossless: stringers {laid:?}; joints {joints:?}; told {told:?}");
    for (over, edge) in &laid {
        assert!(over.abs() < 0.2 && *edge < 10.0, "{over} m, {edge}°");
    }
    assert_eq!(joints.len(), 6, "a joint at each crossing");
    for w in &joints {
        assert!((w / 705.6 - 2.0).abs() < 0.10, "two nails: {w} N");
    }
}
