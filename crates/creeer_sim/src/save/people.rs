//! The `PEOP` section (version 8, G1.2d): players' characters as people, by their avatars'
//! entity ids: their health, and a fallen one's ragdoll (its segments' entity ids, the
//! pelvis the avatar itself first; how long it has lain still, how long dead).

use super::SaveError;
use creeer_math::codec::{DecodeError, Reader, Writer};

/// A person.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedPerson {
    /// Its avatar's entity id.
    pub id: u32,
    /// Its health (a share: 1 whole, 0 dead).
    pub health: f64,
    /// Fallen: its segments' entity ids, the avatar first (empty: standing).
    pub parts: Vec<u32>,
    /// Ticks it has lain still, and been dead.
    pub still: u32,
    pub dead_for: u32,
    /// What each of the body's parts has taken (shares of a whole health;
    /// version 18+: before, a loaded person's loss was its torso's).
    pub hurt: [f64; 4],
}

/// The people as the section holds them.
pub(super) fn people_bytes(people: &[SavedPerson]) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(people.len() as u64);
    for p in people {
        w.u32(p.id);
        w.f64(p.health);
        w.put(&p.parts);
        w.u32(p.still);
        w.u32(p.dead_for);
        for h in &p.hurt {
            w.f64(*h);
        }
    }
    w.finish()
}

/// The people from the section. `version` ≥ 18 carries `hurt`; versions
/// 18..31 trail it with the blade byte version 32 drops (GS-3: the edge
/// follows the held tool's pose, no mode survives to save) — read and
/// discarded here, so a pre-32 save loads exactly as it did, hurt and
/// all. Older still, all-zero hurt reads as the torso loss the old
/// restore formed, so a pre-18 save loads exactly as it did either.
pub(super) fn people_from(bytes: &[u8], version: u32) -> Result<Vec<SavedPerson>, SaveError> {
    let mut r = Reader::new(bytes);
    let people = (0..r.count(17)?)
        .map(|_| {
            let id = r.u32()?;
            let health = r.finite()?;
            let mut p = SavedPerson {
                id,
                health,
                parts: r.get()?,
                still: r.u32()?,
                dead_for: r.u32()?,
                ..SavedPerson::default()
            };
            if version >= 18 {
                p.hurt = [r.finite()?, r.finite()?, r.finite()?, r.finite()?];
                if version < 32 {
                    // The dropped blade byte (v18..31): consumed, never read.
                    let _: bool = r.get()?;
                }
            } else {
                p.hurt = [0.0, 1.0 - health.clamp(0.0, 1.0), 0.0, 0.0];
            }
            Ok(p)
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    r.end()?;
    Ok(people)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person() -> SavedPerson {
        SavedPerson {
            id: 7,
            health: 0.4,
            parts: Vec::new(),
            still: 3,
            dead_for: 0,
            hurt: [0.1, 0.2, 0.3, 0.4],
            ..SavedPerson::default()
        }
    }

    /// One person as version 18..31 wrote them: hurt, then the trailing
    /// blade byte version 32 drops (GS-3; the byte itself is discarded).
    fn v31_bytes(p: &SavedPerson) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(1);
        w.u32(p.id);
        w.f64(p.health);
        w.put(&p.parts);
        w.u32(p.still);
        w.u32(p.dead_for);
        for h in &p.hurt {
            w.f64(*h);
        }
        w.put(&true);
        w.finish()
    }

    #[test]
    fn pre_32_people_still_load_their_hurt() {
        let p = person();
        let got = people_from(&v31_bytes(&p), 31).expect("v31 people read");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].hurt, p.hurt, "hurt survives the version gate");
        assert_eq!(got[0].health, p.health);
        assert_eq!(got[0].id, p.id);
    }

    #[test]
    fn version_32_people_round_trip_without_the_blade_byte() {
        let p = vec![person()];
        let bytes = people_bytes(&p);
        assert_eq!(
            people_from(&bytes, 32).expect("v32 people read"),
            p,
            "v32 round-trips byte-identical in meaning"
        );
        assert_eq!(
            v31_bytes(&person()).len(),
            bytes.len() + 1,
            "exactly one blade byte per person dropped at v32"
        );
    }
}
