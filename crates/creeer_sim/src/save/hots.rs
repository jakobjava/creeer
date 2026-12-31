//! The `HOTS` section (version 35, fire step 9): each live hearth's
//! exact continuation state, keyed by its bed entity id, with the
//! site's stated airflow and crucible exchange beside it. A save
//! without the section (every version to 34) reads with no hearth
//! state: sites rebuild from their persisted bulks as before — the
//! one migration site, missing meaning "rebuild cold" exactly as
//! pre-35 load behaved. The section is written only when a site is
//! live, like every optional section here.

use super::SaveError;
use crate::hearth::HearthState;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

/// One live hearth's saved continuation (see the module docs).
#[derive(Clone, Debug, PartialEq)]
pub struct SavedHearth {
    /// The bed bulk's entity id (the restore key).
    pub bed: u32,
    /// The site's stated airflow (m3/s at ambient conditions).
    pub airflow_m3_s: f64,
    /// The crucible's outer exchange area (m2; 0 with no crucible).
    pub exchange_area_m2: f64,
    /// The crucible material's emissivity.
    pub crucible_emissivity: f64,
    /// The hearth parcel's exact state.
    pub state: HearthState,
}

impl Encode for SavedHearth {
    fn encode(&self, w: &mut Writer) {
        w.u32(self.bed);
        w.f64(self.airflow_m3_s);
        w.f64(self.exchange_area_m2);
        w.f64(self.crucible_emissivity);
        w.put(&self.state);
    }
}

impl Decode for SavedHearth {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let saved = Self {
            bed: r.u32()?,
            airflow_m3_s: r.finite()?,
            exchange_area_m2: r.finite()?,
            crucible_emissivity: r.finite()?,
            state: r.get()?,
        };
        let ok = saved.airflow_m3_s >= 0.0
            && saved.exchange_area_m2 >= 0.0
            && (0.0..=1.0).contains(&saved.crucible_emissivity);
        if !ok {
            return Err(r.error("saved hearth out of range"));
        }
        Ok(saved)
    }
}

/// The section's bytes.
pub(super) fn hearths_bytes(hearths: &[SavedHearth]) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(hearths.len() as u64);
    for h in hearths {
        w.put(h);
    }
    w.finish()
}

/// The section from its bytes (any version: the section's presence
/// is the gate, older saves simply carry none).
pub(super) fn hearths_from(bytes: &[u8]) -> Result<Vec<SavedHearth>, SaveError> {
    let mut r = Reader::new(bytes);
    let hearths = (0..r.count(32)?)
        .map(|_| r.get())
        .collect::<Result<Vec<_>, DecodeError>>()?;
    r.end()?;
    Ok(hearths)
}
