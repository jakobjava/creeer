//! A blade drawn along a line (ADR-0129): the hand's own motion, told as it goes, and where on
//! a tool that blade is, so a client can lay it on the wood where the player wants it.

use super::Target;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// Part of a stroke with the blade in hand: laid at `target`, pressed `into` it and drawn
/// `along` its own line (unit vectors, the world's), `travel` metres back and forth since the
/// part told before. An edge that is pushed (ADR-0130) went over the work by `swept` (m) since
/// then, to `target`; one drawn along its line, not at all. A point (ADR-0134) goes as an edge
/// that is pushed does; set down, it has not gone yet. A bit (ADR-0157) is set with its tip at
/// `target` on the face; `travel` is what the hand on its crank has gone round, and `swept` nought as
/// long as it stays in the hole it is in: set anew, it came down onto the wood by that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub target: Target,
    pub into: DVec3,
    pub along: DVec3,
    pub travel: f64,
    pub swept: DVec3,
    /// A file is turned onto its narrow side (ADR-0155). An edge that is pushed lies across all of a
    /// piece (ADR-0160): `target` is where its shaving began, `into` the wood from there, `travel` how
    /// thick it is held to take that, and `swept` all of its way since.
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
    /// How far apart its teeth are and how wide a kerf they cut (m; 0, 0: a smooth edge).
    pub teeth: (f64, f64),
    /// How sharp a pushed one is: its wedge's whole angle (rad) and its edge's radius (m).
    pub keen: (f64, f64),
    /// It is a bit's point, turned by a crank (ADR-0157): `at` is its screw's tip, `out` the way in.
    pub bit: Option<Bit>,
}

/// A bit on a crank: how far out it cuts and how far a turn takes it in, how far its screw goes
/// before what cuts, how far behind its tip the pad is that it is leant on, and how far from its axis
/// the hand goes round (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bit {
    pub radius: f64,
    pub pitch: f64,
    pub lead: f64,
    pub back: f64,
    pub throw: f64,
}

impl Bit {
    fn all(&self) -> [f64; 5] {
        [self.radius, self.pitch, self.lead, self.back, self.throw]
    }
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
        w.f64(self.teeth.0);
        w.f64(self.teeth.1);
        w.f64(self.keen.0);
        w.f64(self.keen.1);
        w.u8(u8::from(self.bit.is_some()));
        for x in self.bit.iter().flat_map(Bit::all) {
            w.f64(x);
        }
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
            teeth: (r.finite()?, r.finite()?),
            keen: (r.finite()?, r.finite()?),
            bit: match r.u8()? {
                0 => None,
                1 => Some(Bit {
                    radius: r.finite()?,
                    pitch: r.finite()?,
                    lead: r.finite()?,
                    back: r.finite()?,
                    throw: r.finite()?,
                }),
                _ => return Err(r.error("neither a bit nor none")),
            },
        })
    }
}
