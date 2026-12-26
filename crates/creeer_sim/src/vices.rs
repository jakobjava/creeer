//! What bench vices measure (`data/vices.ron`, ADR-0149).

use creeer_data::Data;
use creeer_data::merge::{Step, ron_list};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use serde::Deserialize;

/// Its screws: their radius, how far each is from the jaw's middle, how far under the bench's top
/// they lie, and how far they reach back under it with the jaw home (m).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screws {
    pub radius: f64,
    pub aside: f64,
    pub under: f64,
    pub back: f64,
}

/// A vice's measures (m).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measures {
    pub name: String,
    /// The jaw: along the edge, up, and out.
    #[serde(deserialize_with = "size")]
    pub jaw: DVec3,
    pub jaw_material: String,
    pub screws: Screws,
    pub screw_material: String,
    /// The bars they are turned by: radius and length.
    pub handles: (f64, f64),
    /// How far it stands open with nothing in it, and how fast it is wound (m/s).
    pub opens: f64,
    pub closes: f64,
}

fn size<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DVec3, D::Error> {
    <(f64, f64, f64)>::deserialize(d).map(|(x, y, z)| DVec3::new(x, y, z))
}

impl Measures {
    /// A screw's length: from under the bench, through the jaw, to a hand's breadth before it.
    pub fn screw_length(&self) -> f64 {
        self.screws.back + self.jaw.z + 2.0 * self.jaw.z
    }

    /// Where the jaw and its two screws are off its mouth (x along the edge, y up, z out), `open`
    /// so far.
    pub fn places(&self, open: f64) -> [Frame64; 3] {
        let jaw = DVec3::new(0.0, -0.5 * self.jaw.y, open + 0.5 * self.jaw.z);
        // (A screw's own length is its x.)
        let turn = DQuat::from_rotation_y(-std::f64::consts::FRAC_PI_2);
        let middle = open - self.screws.back + 0.5 * self.screw_length();
        let screw = |side: f64| {
            let at = DVec3::new(side * self.screws.aside, -self.screws.under, middle);
            Frame64::new(at, turn)
        };
        [Frame64::from_position(jaw), screw(-1.0), screw(1.0)]
    }
}

/// The vices of every pack of `data`.
///
/// # Errors
/// If a row is no vice.
pub fn load(data: &Data) -> Result<Vec<Measures>, String> {
    let mut all: Vec<Measures> = Vec::new();
    for step in &data.table("vices", "vices.ron").steps {
        if let Step::File { pack, path, text } = step {
            let rows: Vec<Measures> = ron_list(text).map_err(|e| format!("{pack}: {path}: {e}"))?;
            for row in rows {
                let sizes = [
                    row.jaw.min_element(),
                    row.screws.radius,
                    row.opens,
                    row.closes,
                ];
                if sizes.iter().any(|s| !(s.is_finite() && *s > 0.0)) {
                    return Err(format!("{pack}: {path}: {}: no such measures", row.name));
                }
                all.retain(|m| m.name != row.name);
                all.push(row);
            }
        }
    }
    Ok(all)
}
