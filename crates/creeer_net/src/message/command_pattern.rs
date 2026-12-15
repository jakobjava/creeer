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
        w.put(&self.at);
        w.varint(self.points.len() as u64);
        for p in &self.points {
            w.put(p);
        }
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
        let at: DVec3 = r.get()?;
        if !at.is_finite() {
            return Err(r.error("a print point that is not finite"));
        }
        // Points trail last at exactly 16 bytes each, so the count
        // bounds against what is left with nothing after them (a
        // trailing field would cap the count below the spec bound).
        let n = r.count(16)?;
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

#[cfg(test)]
mod tests {
    use super::super::{from_bytes, to_bytes};
    use super::PatternPrint;
    use creeer_math::det;
    use creeer_math::glam::DVec3;

    fn print_with(n: usize) -> PatternPrint {
        let points = (0..n)
            .map(|k| {
                #[allow(clippy::cast_precision_loss)]
                let a = k as f64 * std::f64::consts::TAU / 32.0;
                let (s, c) = det::sin_cos(a);
                [(0.09 + 0.02 * s) * c, (0.09 + 0.02 * s) * s]
            })
            .collect();
        PatternPrint {
            name: "Trip Hammer Cam".into(),
            kind: 1,
            symmetry: 1,
            pitch_radius: 0.126,
            bore_radius: 0.045,
            thickness: 0.06,
            points,
            at: DVec3::new(1.0, 2.0, 3.0),
        }
    }

    #[test]
    fn every_allowed_pattern_roundtrips_the_wire() {
        // The cam preset carries 32 sector points; the spec bound is 512.
        for n in [3usize, 32, 512] {
            let print = print_with(n);
            let back: PatternPrint =
                from_bytes(&to_bytes(&print)).expect("the pattern reads back whole");
            assert_eq!(back, print, "{n} points roundtrip");
        }
        let too_many = print_with(513);
        assert!(
            from_bytes::<PatternPrint>(&to_bytes(&too_many)).is_err(),
            "513 points is past the spec bound and refused"
        );
    }
}
