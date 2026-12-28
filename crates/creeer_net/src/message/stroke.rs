//! A blade drawn along a line (ADR-0129): the hand's own motion, told as it goes, and where on
//! a tool that blade is, so a client can lay it on the wood where the player wants it.

use super::Target;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// Part of a stroke with the blade in hand: laid at `target`, pressed `into` it and drawn
/// `along` its own line (unit vectors, the world's), `travel` metres back and forth since the
/// part told before. An edge that is pushed (ADR-0130) went over the work by `swept` (m) since
/// then, to `target`; one drawn along its line, not at all. A point (ADR-0134) goes as an edge
/// that is pushed does; set down, it has not gone yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub target: Target,
    pub into: DVec3,
    pub along: DVec3,
    pub travel: f64,
    pub swept: DVec3,
    /// A file is turned onto its narrow side (ADR-0155).
    pub narrow: bool,
}

impl Encode for Stroke {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.target);
        w.put(&self.into);
        w.put(&self.along);
        w.f64(self.travel);
        w.put(&self.swept);
        w.u8(u8::from(self.narrow));
    }
}

impl Decode for Stroke {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            target: r.get()?,
            into: r.get()?,
            along: r.get()?,
            travel: r.finite()?,
            swept: r.get()?,
            narrow: r.u8()? != 0,
        })
    }
}

/// A tool's blade, in the frame its parts are told in: the middle of its cutting edge, the way
/// it runs (forward, away from the grip), the way it faces into the work, and its length (m);
/// and whether it cuts pushed the way it faces, over the work, not drawn to and fro. A point that
/// draws lines (ADR-0134) is one without length, running and facing the way it points. A file's
/// (ADR-0151) is so `wide` (m; 0 for all others): it goes over the wood wherever the hand goes; and
/// so `thick` (m; 0 for all others), which is how wide it is turned onto its edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnEdge {
    pub at: DVec3,
    pub along: DVec3,
    pub out: DVec3,
    pub length: f64,
    pub pushed: bool,
    pub wide: f64,
    pub thick: f64,
}

impl Encode for DrawnEdge {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.at);
        w.put(&self.along);
        w.put(&self.out);
        w.f64(self.length);
        w.u8(u8::from(self.pushed));
        w.f64(self.wide);
        w.f64(self.thick);
    }
}

impl Decode for DrawnEdge {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            at: r.get()?,
            along: r.get()?,
            out: r.get()?,
            length: r.finite()?,
            pushed: match r.u8()? {
                0 => false,
                1 => true,
                _ => return Err(r.error("neither pushed nor drawn")),
            },
            wide: r.finite()?,
            thick: r.finite()?,
        })
    }
}
