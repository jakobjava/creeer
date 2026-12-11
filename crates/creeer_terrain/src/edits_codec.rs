//! The saved form of the edit log ([`Edits::to_bytes`] / [`Edits::from_bytes`]) and its
//! refusal of brushes no tool makes. Split from `edits.rs` for the 400-line limit.

use crate::edits::{Brush, Edit, Edits, MAX_BRUSH_RADIUS, MAX_TUNNEL_LENGTH};
use creeer_math::glam::DVec3;

/// File signature of a saved edit log.
const MAGIC: &[u8; 8] = b"CREEDITS";
/// Format version of [`Edits::to_bytes`].
pub const FORMAT_VERSION: u32 = 1;

/// Why a saved edit log could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditsError(pub String);

impl std::fmt::Display for EditsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EditsError {}

impl Edits {
    /// The log as bytes: signature, version, count, then each edit (little-endian; floats
    /// bit-exact, so a loaded world is identical to the saved one).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(20 + self.len() * 59);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&(self.len() as u64).to_le_bytes());
        for edit in self.log() {
            let (fill, rock) = match edit {
                Edit::Dig(_) => (0u8, 0u16),
                Edit::Fill(_, rock) => (2, *rock),
            };
            let floats: Vec<f64> = match *edit.brush() {
                Brush::Sphere { center, radius } => {
                    out.push(fill);
                    vec![center.x, center.y, center.z, radius]
                }
                Brush::Capsule { a, b, radius } => {
                    out.push(fill + 1);
                    vec![a.x, a.y, a.z, b.x, b.y, b.z, radius]
                }
            };
            out.extend_from_slice(&rock.to_le_bytes());
            for f in floats {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        out
    }

    /// Reads a log written by [`Self::to_bytes`]. A brush larger than a tool makes (radius
    /// over [`MAX_BRUSH_RADIUS`] m, a capsule axis over [`MAX_TUNNEL_LENGTH`] m) is refused
    /// *before* the edit is indexed, so a crafted log cannot hang the reader enumerating
    /// index cells for a planet-sized brush.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EditsError> {
        let err = |what: &str| EditsError(format!("edit log: {what}"));
        let mut at = 0usize;
        let mut take = |n: usize| -> Result<&[u8], EditsError> {
            let slice = bytes.get(at..at + n).ok_or_else(|| err("truncated"))?;
            at += n;
            Ok(slice)
        };
        if take(8)? != MAGIC {
            return Err(err("not an edit log"));
        }
        let version = u32::from_le_bytes(take(4)?.try_into().expect("4 bytes"));
        if version != FORMAT_VERSION {
            return Err(err(&format!("unsupported version {version}")));
        }
        let count = u64::from_le_bytes(take(8)?.try_into().expect("8 bytes"));
        let mut edits = Self::default();
        for _ in 0..count {
            let tag = take(1)?[0];
            let rock = u16::from_le_bytes(take(2)?.try_into().expect("2 bytes"));
            let mut float = || -> Result<f64, EditsError> {
                let f = f64::from_le_bytes(take(8)?.try_into().expect("8 bytes"));
                if f.is_finite() {
                    Ok(f)
                } else {
                    Err(err("non-finite number"))
                }
            };
            let brush = match tag & 1 {
                0 => Brush::Sphere {
                    center: DVec3::new(float()?, float()?, float()?),
                    radius: float()?,
                },
                _ => Brush::Capsule {
                    a: DVec3::new(float()?, float()?, float()?),
                    b: DVec3::new(float()?, float()?, float()?),
                    radius: float()?,
                },
            };
            if brush.radius() <= 0.0 {
                return Err(err("brush radius must be positive"));
            }
            let oversized = brush.radius() > MAX_BRUSH_RADIUS
                || matches!(brush, Brush::Capsule { a, b, .. } if (b - a).length() > MAX_TUNNEL_LENGTH);
            if oversized {
                return Err(err("a brush larger than a tool's"));
            }
            edits.push(match tag {
                0 | 1 => Edit::Dig(brush),
                2 | 3 => Edit::Fill(brush, rock),
                _ => return Err(err(&format!("unknown edit kind {tag}"))),
            });
        }
        if at != bytes.len() {
            return Err(err("trailing bytes"));
        }
        Ok(edits)
    }
}
