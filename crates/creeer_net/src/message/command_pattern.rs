//! A draft pattern printed as a paper sheet in the world (research
//! `g3-drafting-jig` §3.3, §4 step 5): the pad's radial outline carried
//! as plain wire fields (the net crate knows no building types) to the
//! server, which validates it as a [`PatternPrint`] and makes the sheet
//! a solid there. Tag 34 on `Command` (protocol 56; the save format is
//! untouched — the sheet is an ordinary solid).

use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// Most sector points one printed pattern may carry (the building
/// pattern's own bound: an expanded contour of ≤512 vertices).
const MAX_POINTS: usize = 512;

/// A radial pattern to print on a paper sheet at `at` (m, world): the
/// drafting pad's outline as wire fields. `kind` is 0 gear, 1 cam,
/// 2 wheel (the pad's part kinds); radii and points are metres.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternPrint {
    pub name: String,
    pub kind: u8,
    pub symmetry: u16,
    pub pitch_radius: f64,
    pub bore_radius: f64,
    pub thickness: f64,
    pub points: Vec<[f64; 2]>,
    pub at: DVec3,
}

fn text(w: &mut Writer, s: &str) {
    w.bytes_with_length(s.as_bytes());
}

fn read_text(r: &mut Reader<'_>) -> Result<String, DecodeError> {
    let bytes = r.bytes_with_length()?;
    String::from_utf8(bytes.to_vec()).map_err(|_| r.error("text not UTF-8"))
}

impl Encode for PatternPrint {
    fn encode(&self, w: &mut Writer) {
        text(w, &self.name);
        w.u8(self.kind);
        w.u16(self.symmetry);
        w.f64(self.pitch_radius);
        w.f64(self.bore_radius);
        w.f64(self.thickness);
        w.varint(self.points.len() as u64);
        for p in &self.points {
            w.put(p);
        }
        w.put(&self.at);
    }
}

impl Decode for PatternPrint {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let name = read_text(r)?;
        let kind = r.u8()?;
        if kind > 2 {
            return Err(r.error("unknown pattern kind"));
        }
        let symmetry = r.u16()?;
        let pitch_radius = r.finite()?;
        let bore_radius = r.finite()?;
        let thickness = r.finite()?;
        // 17 bytes a point against what is left, then the pattern bound.
        let n = r.count(17)?;
        if n > MAX_POINTS {
            return Err(r.error("a pattern with too many points"));
        }
        let mut points = Vec::with_capacity(n);
        for _ in 0..n {
            let [x, y]: [f64; 2] = r.get()?;
            if !x.is_finite() || !y.is_finite() {
                return Err(r.error("a pattern point that is not finite"));
            }
            points.push([x, y]);
        }
        let at: DVec3 = r.get()?;
        if !at.is_finite() {
            return Err(r.error("a print point that is not finite"));
        }
        Ok(Self {
            name,
            kind,
            symmetry,
            pitch_radius,
            bore_radius,
            thickness,
            points,
            at,
        })
    }
}
