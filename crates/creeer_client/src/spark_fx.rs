//! Percussion spark shower visual FX (LAWS 7 & 10: purely physical spark bursts scaled
//! by burst thermal energy J, never branching on tool or material names).
//!
//! Each burst spawns a deterministic cone of incandescent streaks around the outward surface
//! normal with ballistic gravity, air drag, and blackbody cooling colour via
//! `creeer_art::blackbody::glow_srgb` (~1800 K yellow-white -> orange-red -> dark over ~0.35 s).
//! Rendered as smooth velocity-aligned streaks into the existing `DebugLines` pass with a
//! fixed-capacity pool (zero heap allocations during `step` and `draw`).

use creeer_math::glam::DVec3;
use creeer_render::DebugLines;

/// Hard cap on simultaneously live visual spark streaks.
pub const MAX_SPARKS: usize = 256;
/// Minimum and maximum sparks spawned per physical spark burst.
pub const MIN_BURST_COUNT: usize = 6;
pub const MAX_BURST_COUNT: usize = 28;
/// Earth-scale gravitational acceleration (m/s^2) for local ballistic arcs.
const GRAVITY: f64 = 9.81;
/// Velocity trail duration (s) controlling streak length on screen.
const STREAK_DT: f64 = 0.022;
/// Minimum visible streak length (m) so slow cooling embers stay crisp.
const MIN_STREAK_LEN: f64 = 0.015;
/// Above this squared radius (m^2), radial planet up is used instead of +Y.
const PLANET_RADIUS_SQ: f64 = 1.0e6;
/// Largest single step dt (s) to keep sparks smooth across frame stalls.
const MAX_DT: f64 = 0.1;

#[derive(Clone, Copy, Debug)]
struct Spark {
    pos: DVec3,
    vel: DVec3,
    gravity: DVec3,
    drag: f64,
    age: f64,
    life: f64,
    peak_k: f64,
}

/// Fixed-capacity pool of incandescent percussion sparks.
#[derive(Debug)]
pub struct SparkFx {
    sparks: Vec<Spark>,
    bursts: u64,
}

impl Default for SparkFx {
    fn default() -> Self {
        Self::new()
    }
}

impl SparkFx {
    /// Creates an empty pool pre-allocated to [`MAX_SPARKS`].
    pub fn new() -> Self {
        Self {
            sparks: Vec::with_capacity(MAX_SPARKS),
            bursts: 0,
        }
    }

    /// Number of currently live sparks.
    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.sparks.len()
    }

    /// True when no sparks are currently alive.
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.sparks.is_empty()
    }

    /// Spawns a deterministic burst of incandescent sparks at world `at` (m) ejected
    /// into a hemisphere cone around outward `normal` with burst energy `energy_j` (J).
    pub fn spawn(&mut self, at: DVec3, normal: DVec3, energy_j: f64) {
        if !(energy_j.is_finite() && energy_j > 0.0 && at.is_finite() && normal.is_finite()) {
            return;
        }
        let up = if at.length_squared() > PLANET_RADIUS_SQ {
            at.normalize()
        } else {
            DVec3::Y
        };
        let n = normal.normalize_or(up);
        let (t1, t2) = tangent_basis(n);
        let gravity = -up * GRAVITY;
        let count = burst_count(energy_j);
        let energy_scale = energy_j.clamp(0.0, 4.0).sqrt();
        let base_speed = (2.6 + 1.8 * energy_scale).min(6.5);
        let base_temp = (1650.0 + 180.0 * energy_j.min(3.0).sqrt()).clamp(1500.0, 1980.0);

        let mut rng = Rng::seeded(at, n, energy_j, self.bursts);
        self.bursts = self.bursts.wrapping_add(1);

        for _ in 0..count {
            let u1 = rng.unit();
            let u2 = rng.unit();
            let u3 = rng.unit();
            let u4 = rng.unit();
            let u5 = rng.unit();
            let u6 = rng.unit();
            // Hemisphere cone around `n`, biased slightly off the tangent plane.
            let cos_theta = 0.25 + 0.75 * u1;
            let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
            let phi = std::f64::consts::TAU * u2;
            let (s_phi, c_phi) = creeer_math::det::sin_cos(phi);
            let dir = (n * cos_theta + (t1 * c_phi + t2 * s_phi) * sin_theta).normalize_or(n);
            let speed = base_speed * (0.55 + 0.75 * u3);
            let life = 0.26 + 0.16 * u4;
            let peak_k = (base_temp + 140.0 * (u5 - 0.5)).clamp(1450.0, 2050.0);
            let drag = 3.2 + 2.2 * u6;
            if self.sparks.len() >= MAX_SPARKS {
                self.sparks.swap_remove(0);
            }
            self.sparks.push(Spark {
                pos: at + n * 0.008,
                vel: dir * speed,
                gravity,
                drag,
                age: 0.0,
                life,
                peak_k,
            });
        }
    }

    /// Advances all live sparks by `dt` seconds (ballistic gravity + air drag, zero allocations).
    pub fn step(&mut self, dt: f64) {
        if !(dt.is_finite() && dt > 0.0) {
            return;
        }
        let dt = dt.min(MAX_DT);
        let mut i = 0;
        while i < self.sparks.len() {
            let s = &mut self.sparks[i];
            s.age += dt;
            if s.age >= s.life {
                self.sparks.swap_remove(i);
                continue;
            }
            s.vel += s.gravity * dt;
            s.vel *= creeer_math::det::exp(-s.drag * dt);
            s.pos += s.vel * dt;
            i += 1;
        }
    }

    /// Appends velocity-aligned blackbody spark streaks into `lines` (zero allocations).
    pub fn draw(&self, lines: &mut DebugLines) {
        for s in &self.sparks {
            let t = (s.age / s.life).clamp(0.0, 1.0);
            let cool = (1.0 - t) * (1.0 - t);
            let temp_k = 800.0 + (s.peak_k - 800.0) * cool;
            let Some(srgb) = creeer_art::blackbody::glow_srgb(temp_k) else {
                continue;
            };
            #[allow(clippy::cast_possible_truncation)] // visual streak color/alpha
            let color = [
                f32::from(srgb.0[0]) / 255.0,
                f32::from(srgb.0[1]) / 255.0,
                f32::from(srgb.0[2]) / 255.0,
                ((1.0 - t) * 1.6).clamp(0.0, 1.0) as f32,
            ];
            let offset = s.vel * STREAK_DT;
            let len = offset.length();
            let tail = if len >= MIN_STREAK_LEN {
                s.pos - offset
            } else if len > 1e-6 {
                s.pos - offset * (MIN_STREAK_LEN / len)
            } else {
                s.pos - s.gravity.normalize_or(DVec3::NEG_Y) * MIN_STREAK_LEN
            };
            lines.line(tail, s.pos, color);
        }
    }
    /// Drains replicated spark events for this frame, spawns visual streaks, steps/draws
    /// the pool, and triggers crisp physical spark audio feedback.
    pub(crate) fn update(
        &mut self,
        planet: &mut crate::planet_view::PlanetView,
        lines: &mut DebugLines,
        camera: &creeer_render::Camera,
        dt: f64,
    ) {
        for ev in planet.session.connection.drain_sparks() {
            self.spawn(ev.at, ev.normal, ev.energy_j);
            planet.sound.spark(ev.at, ev.energy_j, camera.position);
        }
        self.step(dt);
        self.draw(lines);
    }
}

/// Deterministic spark count scaled by burst energy (J), clamped to [`MIN_BURST_COUNT`]..=[`MAX_BURST_COUNT`].
pub fn burst_count(energy_j: f64) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped finite positive
    let n = (6.0 + energy_j.clamp(0.0, 10.0) * 10.0).round() as usize;
    n.clamp(MIN_BURST_COUNT, MAX_BURST_COUNT)
}

/// Cooling temperature (K) at normalized age `t` in `[0, 1]` from `peak_k`.
#[cfg(test)]
pub(crate) fn cooling_temp_k(peak_k: f64, t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    800.0 + (peak_k - 800.0) * (1.0 - t) * (1.0 - t)
}

fn tangent_basis(n: DVec3) -> (DVec3, DVec3) {
    let axis = if n.y.abs() < 0.9 { DVec3::Y } else { DVec3::X };
    let t1 = n.cross(axis).normalize_or(DVec3::X);
    let t2 = n.cross(t1).normalize_or(DVec3::Z);
    (t1, t2)
}

/// Deterministic xorshift64 PRNG for repeatable visual spark fan patterns.
struct Rng(u64);

impl Rng {
    fn seeded(at: DVec3, n: DVec3, energy_j: f64, burst: u64) -> Self {
        let mut h = 0x9E37_79B9_7F4A_7C15_u64 ^ burst.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        for v in [at.x, at.y, at.z, n.x, n.y, n.z, energy_j] {
            h ^= v.to_bits();
            h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
        }
        Self(if h == 0 { 0xD1B5_4A32_D192_ED03 } else { h })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn unit(&mut self) -> f64 {
        #[allow(clippy::cast_precision_loss)] // upper 53 bits map uniformly to [0, 1)
        let f = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        f
    }
}

#[cfg(test)]
#[path = "spark_fx_tests.rs"]
mod tests;
