//! Everything the body does, held to a person's ranges of motion every frame (`anatomy.rs`):
//! standing, walking every way and turning, carrying things small, large and long with the eyes
//! anywhere, taking them up, and striking near and far, low and high.

use super::anatomy::{Reading, readings};
use super::arms::tests::{DT, Flat, KEY, centre, engineer, load, lump};
use super::grasp::{Load, Shape};
use super::{Animator, Body};
use creeer_math::Frame64;
use creeer_math::det::{atan2, sin};
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;
use std::collections::BTreeMap;

/// What a body did: the worst each joint was, and how fast its fastest bone turned.
#[derive(Default)]
struct Seen {
    worst: BTreeMap<(&'static str, Option<usize>), (f64, Reading, usize)>,
    last: Vec<Frame64>,
    fastest: (f64, usize, usize),
    /// Mid blow: a thing struck with is meant to go fast.
    blow: bool,
    frame: usize,
    /// The deepest a knee or an elbow was in the ground (m), which, and when.
    sunk: (f64, usize, usize),
}

impl Seen {
    fn look(&mut self, bones: &[Frame64]) {
        for r in readings(bones) {
            let key = (r.joint, r.side);
            if r.past() > self.worst.get(&key).map_or(0.0, |w| w.0) {
                self.worst.insert(key, (r.past(), r, self.frame));
            }
        }
        for (k, (a, b)) in self.last.iter().zip(bones).enumerate() {
            let rate = a.rotation.angle_between(b.rotation) / DT;
            let rate = if self.blow { 0.5 * rate } else { rate };
            if rate > self.fastest.0 {
                self.fastest = (rate, k, self.frame);
            }
        }
        // Its knees and elbows on the ground at most, not in it (their half thickness).
        for (k, (bone, joint)) in [(7, 6), (13, 12), (4, 3), (10, 9)].into_iter().enumerate() {
            let high = bones[bone].transform_point(bones::joints()[joint].2).y - 0.05;
            if high < self.sunk.0 {
                self.sunk = (high, k, self.frame);
            }
        }
        self.last = bones.to_vec();
        self.frame += 1;
    }

    /// What no person does, said.
    fn say(&self, what: &str, faults: &mut Vec<String>) {
        for (past, r, frame) in self.worst.values() {
            if *past > 1f64.to_radians() {
                let side = r.side.map_or("", |s| ["right ", "left "][s]);
                faults.push(format!(
                    "{what}: {side}{} {:.0}° (to {:.0}°), {:.0}° past, frame {frame}",
                    r.joint,
                    r.angle.to_degrees(),
                    if r.angle > r.range.1 {
                        r.range.1
                    } else {
                        r.range.0
                    }
                    .to_degrees(),
                    past.to_degrees(),
                ));
            }
        }
        if self.sunk.0 < -0.01 {
            let (deep, k, frame) = self.sunk;
            let which = ["right knee", "left knee", "right elbow", "left elbow"][k];
            faults.push(format!(
                "{what}: {which} {:.0} mm in the ground, frame {frame}",
                -deep * 1e3
            ));
        }
        if self.fastest.0 > 35.0 {
            let (rate, bone, frame) = self.fastest;
            faults.push(format!(
                "{what}: bone {bone} turns at {rate:.0} rad/s, frame {frame}"
            ));
        }
    }
}

fn animator() -> Animator {
    let mut animator = Animator::default();
    animator.set_hands(engineer());
    animator.bones(KEY, &Body::Standing(centre(), DQuat::IDENTITY), DT, &Flat);
    animator
}

/// A stone the size of a fist, a block for two hands and a long pole.
fn things() -> [(&'static str, Load); 3] {
    let at = DVec3::ZERO;
    let q = DQuat::IDENTITY;
    let mut out = [
        ("stone", load(DVec3::splat(0.045), lump(0.045), at, q, true)),
        (
            "block",
            load(DVec3::new(0.16, 0.12, 0.12), Vec::new(), at, q, false),
        ),
        (
            "pole",
            load(DVec3::new(1.2, 0.03, 0.03), Vec::new(), at, q, false),
        ),
    ];
    for (k, t) in (8..).zip(&mut out) {
        t.1.id = k;
    }
    out
}

fn way(yaw: f64, pitch: f64) -> DVec3 {
    DQuat::from_rotation_y(yaw) * DQuat::from_rotation_x(-pitch) * DVec3::Z
}

#[test]
fn whatever_it_does_no_joint_goes_past_a_persons() {
    let mut faults = Vec::new();
    // Walking every way and stopping, turning, the eyes anywhere.
    for (name, v) in [
        ("standing", DVec3::ZERO),
        ("walking", DVec3::Z * 1.4),
        ("running", DVec3::Z * 4.0),
        ("backward", DVec3::Z * -1.2),
        ("sideways", DVec3::X * 1.2),
    ] {
        let (mut a, mut seen, mut at) = (animator(), Seen::default(), centre());
        for k in 0..300 {
            let t = f64::from(k) * DT;
            // (Set off and stopped as the body is: at 4 m/s².)
            let speed = v.length();
            let goes = (4.0 * (t - 0.5)).min(4.0 * (3.5 - t)).clamp(0.0, speed);
            at += v.normalize_or_zero() * goes * DT;
            a.looking(
                KEY,
                Some(way(1.2 * sin(t * 1.5), -0.4 + 0.9 * sin(t * 2.3))),
            );
            let bones = a.bones(KEY, &Body::Standing(at, DQuat::IDENTITY), DT, &Flat);
            seen.look(&bones);
        }
        seen.say(name, &mut faults);
    }
    // Jumping standing, walking and running, and off a ledge, and landing.
    for (name, speed, push) in [
        ("jumping", 0.0, 2.8),
        ("jumping walking", 1.4, 2.8),
        ("jumping running", 4.0, 2.8),
        ("stepping off a ledge", 1.4, 0.0),
    ] {
        let (mut a, mut seen, mut at) = (animator(), Seen::default(), centre());
        let (mut climb, mut high) = (0.0, if push > 0.0 { 0.0 } else { 0.4 });
        for k in 0..360 {
            let jumps = push > 0.0 && k % 97 == 90;
            at += DVec3::Z * speed * DT;
            let below = if push > 0.0 || at.z > 1.0 { 0.0 } else { 0.4 };
            climb = if jumps { push } else { climb - 9.8 * DT };
            high += climb * DT;
            if high <= below {
                (high, climb) = (below, 0.0);
            }
            at.y = centre().y + high;
            seen.look(&a.bones(KEY, &Body::Standing(at, DQuat::IDENTITY), DT, &Flat));
        }
        seen.say(name, &mut faults);
    }
    // Carrying, the eyes anywhere.
    for (name, mut thing) in things() {
        for pitch in [-1.4, -0.7, 0.0, 0.7] {
            let (mut a, mut seen) = (animator(), Seen::default());
            for _ in 0..120 {
                a.looking(KEY, Some(way(0.0, pitch)));
                let trunk = a.trunk(KEY).unwrap_or(DVec3::Z);
                thing.frame = thing.borne(centre(), DVec3::Y, trunk);
                a.holding(KEY, Some(&thing));
                seen.look(&a.bones(KEY, &Body::Standing(centre(), DQuat::IDENTITY), DT, &Flat));
            }
            seen.say(&format!("carrying a {name} looking {pitch}"), &mut faults);
        }
    }
    // Striking what lies about, steadied by the free hand within its reach, or stands.
    for at in [
        DVec3::new(0.0, 0.03, 0.47),
        DVec3::new(0.3, 0.03, 0.4),
        DVec3::new(-0.3, 0.03, 0.5),
        DVec3::new(0.0, 0.03, 0.8),
        DVec3::new(0.0, 0.03, 1.04),
        DVec3::new(0.0, 0.8, 0.6),
        DVec3::new(0.0, 1.3, 0.7),
        DVec3::new(0.0, 1.8, 0.6),
        DVec3::new(0.0, 2.0, 0.6),
        DVec3::new(0.0, 0.03, 1.5),
    ] {
        let mut stone = things()[0].1.clone();
        let mut struck = load(
            DVec3::new(0.05, 0.03, 0.05),
            lump(0.03),
            at,
            DQuat::IDENTITY,
            true,
        );
        struck.id = 99;
        let steadied = at.y < 0.1 && at.z < 1.1;
        let (mut a, mut seen) = (animator(), Seen::default());
        let shoulders = creeer_sim::reach::shoulders(centre(), DVec3::Y);
        let to = at - shoulders;
        let pitch = atan2(to.y, to.z);
        for k in 0..150 {
            let trunk = a.trunk(KEY).unwrap_or(DVec3::Z);
            stone.frame = stone.borne(centre(), DVec3::Y, trunk);
            a.looking(KEY, Some(to.normalize()));
            a.holding(KEY, Some(&stone));
            let t = f64::from(k - 30) * DT;
            let swing = match t {
                t if !(0.0..1.0).contains(&t) => None,
                t if t < 0.3 => Some(t / 0.3 - 1.0),
                t if t < 0.42 => Some((t - 0.3) * (t - 0.3) / (0.12 * 0.12)),
                t => Some(1.0 + (t - 0.42) / 0.58),
            };
            a.swing(KEY, swing, pitch);
            a.aims(KEY, swing.map(|_| at + DVec3::Y * 0.03));
            a.steadying(
                KEY,
                (steadied && swing.is_some()).then_some(&(struck.clone(), false)),
            );
            let bones = a.bones(KEY, &Body::Standing(centre(), DQuat::IDENTITY), DT, &Flat);
            // At the blow the stone is on what it strikes, as far as the arm reaches.
            if t > 0.0 && (t - 0.42).abs() < 0.5 * DT {
                let (_, drawn) = a.wielded(KEY).expect("swung");
                let on =
                    Shape::of(&stone).apart(drawn.inverse().transform_point(at + DVec3::Y * 0.03));
                println!("the blow at {at}: {:.0} mm off", on * 1e3);
                // (The body faces what it strikes: aside, only its joints are tried; two metres up
                // and 0.6 m off is past the arm's reach.)
                let within = at.z < 1.1 && at.y < 1.9 && at.x.abs() < 0.1;
                if within && on.abs() > 0.03 {
                    faults.push(format!("the blow at {at} ends {:.0} mm off it", on * 1e3));
                }
            }
            seen.blow = swing.is_some_and(|p| (0.0..1.1).contains(&p));
            seen.look(&bones);
        }
        seen.say(&format!("striking at {at}"), &mut faults);
    }
    putting_down(&mut faults);
    for f in &faults {
        println!("FAULT {f}");
    }
    assert!(faults.is_empty(), "{} faults, as printed", faults.len());
}

/// Things put down on the ground, a table and a steep bed: brought there in the hands and held
/// there a moment, straight ahead and a little aside, near and far, turned as they were carried.
fn putting_down(faults: &mut Vec<String>) {
    let mut things = things().to_vec();
    let cant = load(
        DVec3::new(0.36, 0.05, 0.04),
        Vec::new(),
        DVec3::ZERO,
        DQuat::IDENTITY,
        true,
    );
    things.push(("cant", Load { id: 20, ..cant }));
    for (name, thing) in things {
        for (at, tilt) in [
            (DVec3::new(0.0, 0.05, 0.6), 0.0),
            (DVec3::new(-0.3, 0.05, 0.5), 0.0),
            (DVec3::new(0.3, 0.05, 0.5), 0.0),
            (DVec3::new(0.0, 0.8, 0.6), 0.0),
            (DVec3::new(-0.3, 0.8, 0.5), 0.0),
            (DVec3::new(0.3, 0.8, 0.5), 0.0),
            (DVec3::new(0.0, 1.1, 0.6), -1.05),
            (DVec3::new(0.2, 1.1, 0.6), -1.05),
            (DVec3::new(0.0, 1.5, 0.6), 0.0),
        ] {
            for yaw in [0.0, 0.5, -0.5] {
                let (mut carried, mut thing) = (thing.clone(), thing.clone());
                let (mut a, mut seen) = (animator(), Seen::default());
                let shoulders = creeer_sim::reach::shoulders(centre(), DVec3::Y);
                for k in 0..150 {
                    let trunk = a.trunk(KEY).unwrap_or(DVec3::Z);
                    let borne = carried.borne(centre(), DVec3::Y, trunk);
                    carried.frame = borne;
                    let turn =
                        DQuat::from_rotation_y(yaw) * DQuat::from_rotation_x(tilt) * borne.rotation;
                    let part = ((f64::from(k) * DT - 0.5) / 0.4).clamp(0.0, 1.0);
                    thing.frame = Frame64 {
                        position: borne.position.lerp(at, part),
                        rotation: borne.rotation.slerp(turn, part),
                    };
                    a.looking(KEY, Some((at - shoulders).normalize()));
                    a.holding(KEY, Some(&thing));
                    seen.look(&a.bones(KEY, &Body::Standing(centre(), DQuat::IDENTITY), DT, &Flat));
                }
                seen.say(
                    &format!("putting a {name} down at {at} turned {yaw}"),
                    faults,
                );
            }
        }
    }
}
