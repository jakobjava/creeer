//! The `VICE` section (version 41, ADR-0149 addendum): every bench vice of the world as a save
//! keeps it â€” its host bench and the part of it the vice is on, its mouth off that part, its
//! measures, its jaw and screws by entity id, how far open it is, how far it is wound to what it
//! holds, and what it holds and how (off the mouth, how it lies flat there, and the shape
//! revision it was gripped at). Without it (an earlier version), every vice is gone: its jaw
//! and screws come back loose bodies and what it held falls out.

use super::SaveError;
use crate::vices::{Measures, Screws};
use creeer_math::codec::{Reader, Writer};
use creeer_math::glam::{DQuat, DVec3};

/// What a vice holds, off its mouth (ADR-0149).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedHeld {
    pub id: u32,
    /// Where it was let go of, off the mouth; where it is drawn flat to, off the mouth.
    pub at: (DVec3, DQuat),
    pub flat: (DVec3, DQuat),
    /// The revision of its shape it was gripped at.
    pub revision: u32,
}

/// A bench vice as a save keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedVice {
    pub host: (u32, usize),
    /// Its mouth off its host's part.
    pub mouth: (DVec3, DQuat),
    pub measures: Measures,
    /// The jaw, then its screws.
    pub parts: Vec<u32>,
    /// How far open the jaw is (m), and how far it goes for what is in it.
    pub open: f64,
    pub holds: Vec<SavedHeld>,
    pub grips: f64,
}

fn frame(w: &mut Writer, at: DVec3, turn: DQuat) {
    for v in at.to_array() {
        w.f64(v);
    }
    for v in turn.to_array() {
        w.f64(v);
    }
}

fn un_frame(r: &mut Reader<'_>) -> Result<(DVec3, DQuat), SaveError> {
    let at = DVec3::new(r.finite()?, r.finite()?, r.finite()?);
    let turn = DQuat::from_xyzw(r.finite()?, r.finite()?, r.finite()?, r.finite()?);
    let q = turn.length_squared();
    if (q - 1.0).abs() > 1e-6 {
        return Err(SaveError::Damaged("a vice's frame is no rotation".into()));
    }
    Ok((at, turn.normalize()))
}

fn screws(w: &mut Writer, s: &Screws) {
    for v in [s.radius, s.aside, s.under, s.back] {
        w.f64(v);
    }
}

fn un_screws(r: &mut Reader<'_>) -> Result<Screws, SaveError> {
    let [radius, aside, under, back] = [r.finite()?, r.finite()?, r.finite()?, r.finite()?];
    Ok(Screws {
        radius,
        aside,
        under,
        back,
    })
}

/// The vices as the `VICE` section holds them.
pub(super) fn vices_bytes(vices: &[SavedVice]) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(vices.len() as u64);
    for v in vices {
        w.u32(v.host.0);
        w.varint(v.host.1 as u64);
        frame(&mut w, v.mouth.0, v.mouth.1);
        w.put(&v.measures.name);
        for x in v.measures.jaw.to_array() {
            w.f64(x);
        }
        w.put(&v.measures.jaw_material);
        screws(&mut w, &v.measures.screws);
        w.put(&v.measures.screw_material);
        w.f64(v.measures.handles.0);
        w.f64(v.measures.handles.1);
        w.f64(v.measures.opens);
        w.f64(v.measures.closes);
        w.varint(v.parts.len() as u64);
        for id in &v.parts {
            w.u32(*id);
        }
        w.f64(v.open);
        w.varint(v.holds.len() as u64);
        for h in &v.holds {
            w.u32(h.id);
            frame(&mut w, h.at.0, h.at.1);
            frame(&mut w, h.flat.0, h.flat.1);
            w.u32(h.revision);
        }
        w.f64(v.grips);
    }
    w.finish()
}

/// The vices from the section; older saves carry none.
///
/// # Errors
/// If the bytes are damaged.
pub(super) fn vices_from(bytes: &[u8]) -> Result<Vec<SavedVice>, SaveError> {
    let mut r = Reader::new(bytes);
    let many = r.count(1)?;
    let mut vices = Vec::with_capacity(many.min(4096));
    for _ in 0..many {
        let host = (
            r.u32()?,
            usize::try_from(r.varint()?)
                .map_err(|_| SaveError::Damaged("a host node past this machine".into()))?,
        );
        let mouth = un_frame(&mut r)?;
        let name: String = r.get()?;
        let jaw = DVec3::new(r.finite()?, r.finite()?, r.finite()?);
        let jaw_material: String = r.get()?;
        let screws = un_screws(&mut r)?;
        let screw_material: String = r.get()?;
        let handles = (r.finite()?, r.finite()?);
        let opens = r.finite()?;
        let closes = r.finite()?;
        let measures = Measures {
            name,
            jaw,
            jaw_material,
            screws,
            screw_material,
            handles,
            opens,
            closes,
        };
        let parts = {
            let n = r.count(4)?;
            let mut ids = Vec::with_capacity(n.min(4096));
            for _ in 0..n {
                ids.push(r.u32()?);
            }
            ids
        };
        let open = r.finite()?;
        let holds = {
            let n = r.count(52)?;
            let mut held = Vec::with_capacity(n.min(4096));
            for _ in 0..n {
                let id = r.u32()?;
                let at = un_frame(&mut r)?;
                let flat = un_frame(&mut r)?;
                let revision = r.u32()?;
                held.push(SavedHeld {
                    id,
                    at,
                    flat,
                    revision,
                });
            }
            held
        };
        let grips = r.finite()?;
        vices.push(SavedVice {
            host,
            mouth,
            measures,
            parts,
            open,
            holds,
            grips,
        });
    }
    r.end()?;
    Ok(vices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vice() -> SavedVice {
        SavedVice {
            host: (7, 2),
            mouth: (DVec3::new(0.1, 0.2, 0.3), DQuat::IDENTITY),
            measures: Measures {
                name: "bench".into(),
                jaw: DVec3::splat(0.05),
                jaw_material: "steel".into(),
                screws: Screws {
                    radius: 0.01,
                    aside: 0.1,
                    under: 0.02,
                    back: 0.15,
                },
                screw_material: "steel".into(),
                handles: (0.02, 0.3),
                opens: 0.08,
                closes: 0.02,
            },
            parts: vec![11, 12, 13],
            open: 0.04,
            holds: vec![SavedHeld {
                id: 21,
                at: (DVec3::ZERO, DQuat::IDENTITY),
                flat: (DVec3::X, DQuat::IDENTITY),
                revision: 3,
            }],
            grips: 0.022,
        }
    }

    #[test]
    fn a_vice_round_trips_and_broken_bytes_refuse() {
        let v = vec![vice()];
        assert_eq!(vices_from(&vices_bytes(&v)), Ok(v.clone()));
        assert_eq!(vices_from(&vices_bytes(&Vec::new())), Ok(Vec::new()));
        let mut bad = vices_bytes(&v);
        bad.truncate(bad.len() - 1);
        assert!(vices_from(&bad).is_err());
    }

    #[test]
    fn a_frame_that_is_no_rotation_refuses() {
        let mut v = vice();
        v.mouth.1 = DQuat::from_xyzw(1.0, 1.0, 1.0, 1.0);
        assert!(vices_from(&vices_bytes(&[v])).is_err());
    }
}
