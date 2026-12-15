//! Particles on rails: ships and small bodies that feel every major body but do not pull on
//! them (the restricted n-body problem, ADR-0007).
//!
//! A [`Group`] is a set of particles integrated together: usually one ship alone, but a ship
//! next to an asteroid it is towing by gravity forms a group, so each pulls the other
//! (Newton's third law holds inside a group). The majors come from the [`Ephemeris`],
//! which must cover the span being propagated. Groups are independent of each other and can
//! be propagated in parallel.
//!
//! Propagation stops early when a particle comes closer to a body than a given altitude
//! above its surface ([`Approach`]): the simulation then loads it into a physics bubble, or
//! it has hit the body.

use crate::ephemeris::Ephemeris;
use crate::majors::{self, Push};
use crate::radau::{Forces, Radau, Segment};
use creeer_math::glam::DVec3;

/// A particle's own physical properties.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    /// Mass (kg): pushes accelerate it by F/m.
    pub mass: f64,
    /// Its own gravitational parameter (m³/s²), felt by the others in its group only.
    pub mu: f64,
}

/// A particle came within `altitude` of a body's surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Approach {
    /// Index of the particle in its group.
    pub particle: usize,
    /// Index of the body.
    pub body: usize,
    /// Time of the crossing (s).
    pub t: f64,
}

/// Particles integrated together against the majors.
#[derive(Clone, Debug)]
pub struct Group {
    /// The integrator (positions and velocities are inertial).
    pub radau: Radau,
    /// The particles.
    pub particles: Vec<Particle>,
    /// Pushes on them (`Push::body` is the particle's index).
    pub pushes: Vec<Push>,
}

struct RailsForces<'a> {
    eph: &'a Ephemeris,
    particles: &'a [Particle],
    pushes: &'a [Push],
    majors: Vec<DVec3>,
}

impl Forces for RailsForces<'_> {
    fn accelerations(&mut self, t: f64, x: &[DVec3], _v: &[DVec3], a: &mut [DVec3]) {
        self.eph.positions(t, &mut self.majors);
        let bodies = self.eph.bodies();
        for (x, a) in x.iter().zip(a.iter_mut()) {
            let mut sum = DVec3::ZERO;
            for (body, p) in bodies.iter().zip(&self.majors) {
                // A massless body exerts no force at any separation (and `0 · ∞` at zero
                // separation would be NaN); a massive one at zero separation is singular.
                #[allow(clippy::float_cmp)] // zero is the exact skipped value
                if body.mu == 0.0 {
                    continue;
                }
                let d = *p - *x;
                let r2 = d.length_squared();
                #[allow(clippy::float_cmp)] // zero separation is tested exactly
                if r2 == 0.0 {
                    panic!(
                        "coincident particle and body {}: singular gravity at zero separation",
                        body.name
                    );
                }
                sum += d * (body.mu / (r2 * r2.sqrt()));
            }
            *a = sum;
        }
        // Mutual gravity inside the group, pair by pair.
        for i in 0..x.len() {
            for j in i + 1..x.len() {
                let (mi, mj) = (self.particles[i].mu, self.particles[j].mu);
                if mi == 0.0 && mj == 0.0 {
                    continue;
                }
                let d = x[j] - x[i];
                let r2 = d.length_squared();
                #[allow(clippy::float_cmp)] // zero separation is tested exactly
                if r2 == 0.0 {
                    panic!("coincident particles {i} and {j}: singular gravity at zero separation");
                }
                let inv_r3 = 1.0 / (r2 * r2.sqrt());
                #[allow(clippy::float_cmp)] // zero is the exact skipped value
                if mj != 0.0 {
                    a[i] += d * (mj * inv_r3);
                }
                #[allow(clippy::float_cmp)] // zero is the exact skipped value
                if mi != 0.0 {
                    a[j] -= d * (mi * inv_r3);
                }
            }
        }
        for push in self.pushes {
            if push.active(t, false) {
                a[push.body] += push.force / self.particles[push.body].mass;
            }
        }
    }
}

impl Group {
    /// Particles with inertial states `(x, v)` at time `t`.
    pub fn new(t: f64, states: &[(DVec3, DVec3)], particles: Vec<Particle>) -> Self {
        assert_eq!(states.len(), particles.len(), "one state per particle");
        let x = states.iter().map(|s| s.0).collect();
        let v = states.iter().map(|s| s.1).collect();
        Self {
            // The first step adapts itself; a minute is a harmless start.
            radau: Radau::new(t, x, v, 60.0),
            particles,
            pushes: Vec::new(),
        }
    }

    /// Current time (s).
    pub fn time(&self) -> f64 {
        self.radau.t
    }

    /// Inertial position and velocity of particle `i`.
    pub fn state(&self, i: usize) -> (DVec3, DVec3) {
        (self.radau.x[i], self.radau.v[i])
    }

    /// Adds a push on one of the particles. Validation mirrors
    /// `Ephemeris::push` exactly (audit m2): the interval assertions below are the
    /// same checks with the group indices, so a bad push refuses here at push time
    /// instead of panicking mid-propagation (an out-of-range `body` used to abort
    /// inside the force loop, a reversed interval was silently inert).
    ///
    /// # Panics
    /// If the push starts before the group's current time, ends before it starts,
    /// or names a particle that does not exist.
    pub fn push(&mut self, push: Push) {
        assert!(push.start >= self.radau.t, "the past cannot be pushed");
        assert!(push.end >= push.start, "a push ends after it starts");
        assert!(push.body < self.particles.len(), "no such body");
        self.pushes.push(push);
    }

    /// Propagates until `until`, or until a particle comes within `altitude` of a body's
    /// surface (approaching from farther out; `None`: never stop). The ephemeris must cover
    /// the span.
    pub fn propagate(
        &mut self,
        eph: &Ephemeris,
        until: f64,
        altitude: Option<f64>,
    ) -> Option<Approach> {
        let n = self.radau.len();
        let mut forces = RailsForces {
            eph,
            particles: &self.particles,
            pushes: &self.pushes,
            majors: vec![DVec3::ZERO; eph.len()],
        };
        let mut start = Vec::with_capacity(n);
        while self.radau.t < until {
            let limit =
                majors::next_edge(&self.pushes, self.radau.t).map_or(until, |edge| edge.min(until));
            let t0 = self.radau.t;
            start.clear();
            {
                let a = self.radau.accelerations(&mut forces).to_vec();
                for (i, a) in a.into_iter().enumerate() {
                    let (cx, cv) = self.radau.compensation(i);
                    start.push(Segment {
                        x: self.radau.x[i],
                        v: self.radau.v[i],
                        comp: [cx, cv],
                        a,
                        b: [DVec3::ZERO; 7],
                    });
                }
            }
            let dt = self.radau.step(&mut forces, limit);
            for (i, segment) in start.iter_mut().enumerate() {
                segment.b = *self.radau.last_fit(i);
            }
            let hit = altitude.and_then(|altitude| first_approach(eph, &start, t0, dt, altitude));
            if let Some(hit) = hit {
                // Stop at the crossing.
                let s = (hit.t - t0) / dt;
                let states: Vec<[DVec3; 4]> = start
                    .iter()
                    .map(|seg| {
                        let (x, v) = seg.state(dt, s);
                        [x, v, DVec3::ZERO, DVec3::ZERO]
                    })
                    .collect();
                self.radau.restore(hit.t, states);
                return Some(hit);
            }
        }
        None
    }
}

/// The first time inside a step at which a particle that started outside a body's threshold
/// sphere (radius + `altitude`) is inside it, found by bisection on the dense output.
///
/// The cheap reject compares the starting gap with how far the pair can close over the step:
/// the particle's own motion (its velocity and acceleration, doubled, plus slack) **and the
/// body's travel over the step** (audit M1). The body travel is sampled from the ephemeris at
/// the step's start, middle and end, as the longer of the sampled path length and the
/// fastest sampled speed times the step, doubled: the speeds can miss a faster passage
/// between samples (a periapsis spike), which the doubling covers the way it covers the
/// particle's. A pair that started inside the sphere is not an approach, as before; with the
/// body travel in the reach, a crossing is no longer skipped undetected into that state.
#[allow(clippy::needless_range_loop)] // indices feed the closure
fn first_approach(
    eph: &Ephemeris,
    start: &[Segment],
    t0: f64,
    dt: f64,
    altitude: f64,
) -> Option<Approach> {
    let bodies = eph.bodies();
    let inside = |particle: usize, body: usize, s: f64| {
        let t = (t0 + s * dt).min(eph.end());
        let d = (start[particle].position(dt, s) - eph.position(body, t)).length();
        d < bodies[body].radius + altitude
    };
    // Per body: its position at the step start, and a bound on how far it travels.
    let step_end = (t0 + dt).min(eph.end());
    let step_mid = t0 + 0.5 * (step_end - t0);
    let span = step_end - t0;
    let mut body_starts = Vec::with_capacity(bodies.len());
    let mut body_travel = Vec::with_capacity(bodies.len());
    for body in 0..bodies.len() {
        let (b0, v0) = eph.state(body, t0);
        let (bm, vm) = eph.state(body, step_mid);
        let (b1, v1) = eph.state(body, step_end);
        let sampled_path = (bm - b0).length() + (b1 - bm).length();
        let fastest = span * v0.length().max(vm.length()).max(v1.length());
        body_starts.push(b0);
        body_travel.push(2.0 * sampled_path.max(fastest));
    }
    let mut best: Option<Approach> = None;
    for particle in 0..start.len() {
        let particle_start = start[particle].position(dt, 0.0);
        // Cheap reject: farther than the step's relative motion could bring it.
        let particle_reach =
            (start[particle].v.length() + start[particle].a.length() * dt) * dt * 2.0 + 1e5;
        for body in 0..bodies.len() {
            let threshold = bodies[body].radius + altitude;
            let start_distance = (particle_start - body_starts[body]).length();
            let gap = start_distance - threshold;
            if gap > particle_reach + body_travel[body] || start_distance < threshold {
                continue;
            }
            // Coarse scan for the first inside point, then bisection.
            const SCAN: u32 = 16;
            let Some(k) = (1..=SCAN).find(|&k| inside(particle, body, f64::from(k) / 16.0)) else {
                continue;
            };
            let (mut lo, mut hi) = (f64::from(k - 1) / 16.0, f64::from(k) / 16.0);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if inside(particle, body, mid) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let t = t0 + hi * dt;
            if best.is_none_or(|b| t < b.t) {
                best = Some(Approach { particle, body, t });
            }
        }
    }
    best
}
