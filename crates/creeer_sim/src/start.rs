//! Where a game with nothing begins on a planet (ADR-0170): `planets/<planet>_start.ron`, if the
//! packs have one, names a place on it.

use creeer_data::Data;
use creeer_math::det;
use creeer_math::glam::DVec3;
use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartDef {
    latitude: String,
    longitude: String,
}

/// The file that names the start on `planet` (`"planets/home.ron"`).
pub fn file(planet: &str) -> String {
    format!("{}_start.ron", planet.trim_end_matches(".ron"))
}

/// The way from `planet`'s centre to the start the packs name on it, if they name one.
pub fn direction(data: &Data, planet: &str) -> Result<Option<DVec3>, String> {
    let file = file(planet);
    let Ok(text) = data.file(&file) else {
        return Ok(None);
    };
    let def: StartDef = ron::from_str(text).map_err(|e| format!("{file}: {e}"))?;
    let angle = |what: &str, text: &str| -> Result<f64, String> {
        parse_as(text, Dimension::NONE).map_err(|e| format!("{file}: {what}: {e}"))
    };
    let (sy, cy) = det::sin_cos(angle("latitude", &def.latitude)?);
    let (sx, cx) = det::sin_cos(angle("longitude", &def.longitude)?);
    Ok(Some(DVec3::new(cy * cx, sy, cy * sx)))
}
