//! The `MACH` section (version 7, F7.4): every machine of the world, as its abstract self
//! keeps it (`crate::abstraction::snapshot`): its kind, where it stands, the tick it was
//! built on, its mode, time and stocks, its stretch under way, its fast states.

use super::SaveError;
use crate::abstraction::snapshot::{Snapshot, StretchNumbers};
use creeer_math::codec::{DecodeError, Reader, Writer};
use creeer_math::glam::DVec3;

/// A machine of the world.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedMachine {
    pub id: u32,
    /// What it is (`"powerhouse"`).
    pub kind: String,
    pub at: DVec3,
    pub born: u64,
    pub snapshot: Snapshot,
}

fn floats(w: &mut Writer, v: &[f64]) {
    w.varint(v.len() as u64);
    v.iter().for_each(|&x| w.f64(x));
}

fn read_floats(r: &mut Reader<'_>) -> Result<Vec<f64>, DecodeError> {
    (0..r.count(8)?).map(|_| r.f64()).collect()
}

/// The machines as the section holds them.
pub(super) fn machine_bytes(machines: &[SavedMachine]) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(machines.len() as u64);
    for m in machines {
        let s = &m.snapshot;
        w.u32(m.id);
        w.put(&m.kind);
        w.put(&m.at);
        w.u64(m.born);
        w.u8(u8::from(s.abstract_mode));
        w.f64(s.time);
        floats(&mut w, &s.amounts);
        floats(&mut w, &s.scale);
        w.bytes_with_length(&s.fast);
        match &s.stretch {
            None => w.u8(0),
            Some(st) => {
                w.u8(1);
                floats(&mut w, &st.rates);
                w.varint(st.trends.len() as u64);
                for &(kind, a, b) in &st.trends {
                    w.u8(kind);
                    w.f64(a);
                    w.f64(b);
                }
                [st.at, st.began, st.ends].iter().for_each(|&x| w.f64(x));
            }
        }
        match &s.measured {
            None => w.u8(0),
            Some((t, rates, stocks)) => {
                w.u8(1);
                w.f64(*t);
                floats(&mut w, rates);
                floats(&mut w, stocks);
            }
        }
    }
    w.finish()
}

/// How many stocks a machine keeps: the counts restore indexes blindly, so decode
/// refuses any other count instead of letting restore panic on it (ADR-0008: refused
/// with where, never a crash). The powerhouse's stocks are 2 tank volumes, 3 species
/// moles, 3 heat stores, air and reactor temperature; its stretch carries one rate
/// and one trend per stock, and the last probe measured one rate and one stock per
/// stock. `scale` needs no count: the probe resizes it to the measured rates before
/// indexing it.
const STOCKS: usize = 10;

fn finite(here: &str, field: &str, values: &[f64]) -> Result<(), SaveError> {
    for (k, &x) in values.iter().enumerate() {
        if !x.is_finite() {
            return Err(SaveError::Damaged(format!(
                "{here}: {field}[{k}] is not finite"
            )));
        }
    }
    Ok(())
}

/// One machine as restore needs it: a kind this game handles, the kept counts of
/// stocks, rates and trends, and finite numbers throughout.
fn validate(index: usize, m: &SavedMachine) -> Result<(), SaveError> {
    let here = format!("machine {index} (id {})", m.id);
    // The only machine this game builds or writes is the powerhouse, and restore
    // builds one whatever the kind says: another kind on disk is damaged or foreign,
    // refused here rather than silently restored as a powerhouse.
    if m.kind != "powerhouse" {
        return Err(SaveError::Damaged(format!(
            "{here}: unknown kind {:?}; the only kind this game keeps is \"powerhouse\"",
            m.kind
        )));
    }
    let kept = |field: &str, n: usize| -> Result<(), SaveError> {
        if n == STOCKS {
            Ok(())
        } else {
            Err(SaveError::Damaged(format!(
                "{here}: {field} has {n}; this game keeps {STOCKS}"
            )))
        }
    };
    let s = &m.snapshot;
    kept("amounts", s.amounts.len())?;
    finite(&here, "amounts", &s.amounts)?;
    if !s.time.is_finite() {
        return Err(SaveError::Damaged(format!("{here}: time is not finite")));
    }
    finite(&here, "scale", &s.scale)?;
    if let Some(st) = &s.stretch {
        kept("stretch rates", st.rates.len())?;
        kept("stretch trends", st.trends.len())?;
        finite(&here, "rates", &st.rates)?;
        for (k, &(_, a, b)) in st.trends.iter().enumerate() {
            if !a.is_finite() || !b.is_finite() {
                return Err(SaveError::Damaged(format!(
                    "{here}: trends[{k}] is not finite"
                )));
            }
        }
        for (field, x) in [("at", st.at), ("began", st.began), ("ends", st.ends)] {
            if !x.is_finite() {
                return Err(SaveError::Damaged(format!(
                    "{here}: stretch {field} is not finite"
                )));
            }
        }
    }
    if let Some((t, rates, stocks)) = &s.measured {
        kept("measured rates", rates.len())?;
        kept("measured stocks", stocks.len())?;
        if !t.is_finite() {
            return Err(SaveError::Damaged(format!(
                "{here}: measured time is not finite"
            )));
        }
        finite(&here, "measured rates", rates)?;
        finite(&here, "measured stocks", stocks)?;
    }
    Ok(())
}

/// The machines from the section's bytes.
pub(super) fn machines_from(bytes: &[u8]) -> Result<Vec<SavedMachine>, SaveError> {
    let mut r = Reader::new(bytes);
    let mut machines = Vec::new();
    for index in 0..r.count(20)? {
        let (id, kind, at, born) = (r.u32()?, r.get::<String>()?, r.get::<DVec3>()?, r.u64()?);
        let abstract_mode = r.u8()? == 1;
        let time = r.f64()?;
        let (amounts, scale) = (read_floats(&mut r)?, read_floats(&mut r)?);
        let fast = r.bytes_with_length()?.to_vec();
        let stretch = match r.u8()? {
            0 => None,
            _ => {
                let rates = read_floats(&mut r)?;
                let trends = (0..r.count(17)?)
                    .map(|_| Ok((r.u8()?, r.f64()?, r.f64()?)))
                    .collect::<Result<Vec<_>, DecodeError>>()?;
                let (at, began, ends) = (r.f64()?, r.f64()?, r.f64()?);
                Some(StretchNumbers {
                    rates,
                    trends,
                    at,
                    began,
                    ends,
                })
            }
        };
        let measured = match r.u8()? {
            0 => None,
            _ => Some((r.f64()?, read_floats(&mut r)?, read_floats(&mut r)?)),
        };
        let machine = SavedMachine {
            id,
            kind,
            at,
            born,
            snapshot: Snapshot {
                abstract_mode,
                time,
                amounts,
                stretch,
                measured,
                scale,
                fast,
            },
        };
        validate(index, &machine)?;
        machines.push(machine);
    }
    r.end()?;
    Ok(machines)
}
