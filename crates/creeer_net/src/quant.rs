//! Quantised states: what a snapshot sends of a body, at the precision a client needs.
//!
//! - **Positions** to 1/16384 m (0.06 mm: a blade 1.6 mm thick goes in a kerf of 2.2 mm, and the
//!   piece is told anew at every stroke, since its centre moves with what is sawn off; to a
//!   millimetre it stepped half of one to the side each time, and the blade stood on the kerf's edge,
//!   ADR-0159), as integers in the physics world's frame.
//! - **Orientations** as the three smallest components of the unit quaternion (the largest
//!   follows from them, its sign made positive), 65,535 steps each over ±1/√2: 2·10⁻⁵ of a
//!   component, an angle of about 4·10⁻⁵ rad, in seven bytes.
//! - **Velocities** to 1/256 m/s and rad/s: for interpolating between snapshots and running
//!   a body on past the last one.
//!
//! Quantising is idempotent (a quantised state quantises to itself), so the server compares
//! what it would send with what the client has bit for bit, and a body at rest costs nothing.

use creeer_math::codec::{DecodeError, Reader, Writer};
use creeer_math::glam::{DQuat, DVec3};

/// Positions per metre.
pub const POSITION_SCALE: f64 = 16_384.0;
/// Velocities per m/s (and angular velocities per rad/s).
pub const VELOCITY_SCALE: f64 = 256.0;
/// Half the steps of each of the three smallest quaternion components over [−1/√2, 1/√2].
const ROTATION_STEPS: f64 = 32_767.0;

/// How many bits each of a vector's three takes, by its code (five bits).
#[allow(clippy::cast_possible_truncation)] // 24 at most
const WIDTHS: [u32; 32] = {
    let mut all = [0; 32];
    let mut k = 0;
    while k < 32 {
        all[k] = if k < 25 {
            k as u32
        } else {
            [27, 30, 34, 39, 45, 53, 64][k - 25]
        };
        k += 1;
    }
    all
};

/// A vector quantised to integers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Quantised(pub [i64; 3]);

impl Quantised {
    /// `v` in steps of 1/`scale`.
    pub fn new(v: DVec3, scale: f64) -> Self {
        #[allow(clippy::cast_possible_truncation)] // within ±2⁶³ for any position we use
        Self(v.to_array().map(|x| (x * scale).round() as i64))
    }

    /// The vector, in steps of 1/`scale`.
    pub fn value(self, scale: f64) -> DVec3 {
        #[allow(clippy::cast_precision_loss)] // exact below 2⁵³ steps
        DVec3::from_array(self.0.map(|q| q as f64 / scale))
    }

    /// Writes it less `base` (small for a body that moved little): all three as wide as the widest of
    /// them needs, that width first. (As three varints a centimetre's way of a body cost a byte more
    /// told to 1/16384 m than to 1/1024 m; so it costs no more, and one that stayed one byte, not
    /// three.)
    pub fn write(self, w: &mut Writer, base: Self) {
        let mut off = [0; 3];
        for (o, (q, b)) in off.iter_mut().zip(self.0.iter().zip(base.0)) {
            let d = q.wrapping_sub(b);
            // (Its sign last: small either way.)
            *o = (d.wrapping_shl(1) ^ (d >> 63)).cast_unsigned();
        }
        let needs = 64 - (off[0] | off[1] | off[2]).leading_zeros();
        let code = WIDTHS.iter().position(|w| *w >= needs).unwrap_or(31);
        let (mut bits, mut have) = (code as u128, 5);
        for o in off {
            bits |= u128::from(o) << have;
            have += WIDTHS[code];
            while have >= 8 {
                w.u8((bits & 0xff) as u8);
                bits >>= 8;
                have -= 8;
            }
        }
        if have > 0 {
            w.u8((bits & 0xff) as u8);
        }
    }

    /// Reads one written by [`Self::write`] against `base`.
    ///
    /// # Errors
    /// If the bytes end too soon.
    pub fn read(r: &mut Reader<'_>, base: Self) -> Result<Self, DecodeError> {
        let mut out = [0; 3];
        let mut bits = u128::from(r.u8()?);
        let wide = WIDTHS[(bits & 31) as usize];
        bits >>= 5;
        let mut have = 3;
        for (o, b) in out.iter_mut().zip(base.0) {
            while have < wide {
                bits |= u128::from(r.u8()?) << have;
                have += 8;
            }
            #[allow(clippy::cast_possible_truncation)] // no wider than 64 bits
            let z = (bits & ((1 << wide) - 1)) as u64;
            bits >>= wide;
            have -= wide;
            let d = (z >> 1).cast_signed() ^ -(z & 1).cast_signed();
            *o = d.wrapping_add(b);
        }
        Ok(Self(out))
    }
}

/// An orientation quantised as its three smallest components (a 47-bit word).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rotation(pub u64);

impl Rotation {
    /// `q` (normalised first), its largest component made positive.
    pub fn new(q: DQuat) -> Self {
        let q = q.normalize();
        let c = q.to_array();
        let largest = (0..4)
            .max_by(|&a, &b| c[a].abs().total_cmp(&c[b].abs()))
            .expect("four components");
        let sign = if c[largest] < 0.0 { -1.0 } else { 1.0 };
        let mut word = largest as u64;
        let limit = std::f64::consts::FRAC_1_SQRT_2;
        for k in (0..4).filter(|&k| k != largest) {
            let v = (c[k] * sign).clamp(-limit, limit) / limit;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=65534
            let step = ((v + 1.0) * ROTATION_STEPS).round() as u64;
            word = (word << 16) | step;
        }
        Self(word)
    }

    /// The orientation.
    pub fn value(self) -> DQuat {
        let limit = std::f64::consts::FRAC_1_SQRT_2;
        #[allow(clippy::cast_possible_truncation)] // two bits
        let largest = ((self.0 >> 48) & 3) as usize;
        let mut c = [0.0; 4];
        let mut shift = 32;
        for k in (0..4).filter(|&k| k != largest) {
            #[allow(clippy::cast_precision_loss)] // 16 bits
            let step = ((self.0 >> shift) & 0xffff) as f64;
            c[k] = (step / ROTATION_STEPS - 1.0) * limit;
            shift -= 16;
        }
        let rest: f64 = c.iter().map(|v| v * v).sum();
        c[largest] = (1.0 - rest).max(0.0).sqrt();
        DQuat::from_array(c).normalize()
    }

    /// Writes it (seven bytes: two bits of index, three 16-bit fields).
    pub fn write(self, w: &mut Writer) {
        for k in 0..7 {
            #[allow(clippy::cast_possible_truncation)] // one byte of it
            w.u8((self.0 >> (8 * k)) as u8);
        }
    }

    /// Reads one written by [`Self::write`].
    ///
    /// # Errors
    /// If the bytes end too soon, or it holds bits no rotation has.
    pub fn read(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let mut word = 0u64;
        for k in 0..7 {
            word |= u64::from(r.u8()?) << (8 * k);
        }
        if word >> 50 != 0 {
            return Err(r.error("not a rotation"));
        }
        Ok(Self(word))
    }
}

/// What a snapshot holds of a body (a node of it): where it is, how it is turned and how it
/// moves, quantised.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BodyState {
    /// Position (1/16384 m).
    pub position: Quantised,
    /// Orientation.
    pub rotation: Rotation,
    /// Velocity (1/256 m/s).
    pub velocity: Quantised,
    /// Angular velocity (1/256 rad/s).
    pub spin: Quantised,
    /// Whether it sleeps (rests, and stays put until something wakes it).
    pub asleep: bool,
}

impl BodyState {
    /// The state of a body at `position`, turned by `orientation`, moving at `velocity` and
    /// `spin`.
    pub fn new(
        position: DVec3,
        orientation: DQuat,
        (velocity, spin): (DVec3, DVec3),
        asleep: bool,
    ) -> Self {
        Self {
            position: Quantised::new(position, POSITION_SCALE),
            rotation: Rotation::new(orientation),
            velocity: Quantised::new(velocity, VELOCITY_SCALE),
            spin: Quantised::new(spin, VELOCITY_SCALE),
            asleep,
        }
    }

    /// Position (m).
    pub fn position(&self) -> DVec3 {
        self.position.value(POSITION_SCALE)
    }

    /// Orientation.
    pub fn orientation(&self) -> DQuat {
        self.rotation.value()
    }

    /// Velocity (m/s).
    pub fn velocity(&self) -> DVec3 {
        self.velocity.value(VELOCITY_SCALE)
    }

    /// Angular velocity (rad/s).
    pub fn spin(&self) -> DVec3 {
        self.spin.value(VELOCITY_SCALE)
    }
}

#[cfg(test)]
mod tests;
