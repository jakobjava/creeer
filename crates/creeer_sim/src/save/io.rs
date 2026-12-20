//! `Save` byte serialization (split from `save.rs` for the line limit).

use super::*;

impl Save {
    /// The save as bytes (version [`VERSION`]).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.raw(MAGIC);
        w.u32(VERSION);
        let sections = 4
            + u64::from(!self.water.is_empty())
            + u64::from(!self.parked.is_empty())
            + u64::from(!self.machines.is_empty())
            + u64::from(!self.people.is_empty())
            + u64::from(!self.ages.is_empty())
            + u64::from(!self.items.is_empty())
            + u64::from(!self.trees.is_empty())
            + u64::from(!self.pits.is_empty())
            + u64::from(!self.built.is_empty())
            + u64::from(!self.mech.is_empty())
            + u64::from(!self.solids.is_empty())
            + u64::from(!self.hearths.is_empty())
            + u64::from(!self.slid_partners.is_empty());
        w.varint(sections);
        let mut meta = Writer::new();
        meta.put(&self.planet);
        meta.u64(self.tick);
        meta.u32(self.next_id);
        section(&mut w, b"META", meta.bytes());
        section(&mut w, b"EDIT", &self.edits.to_bytes());
        section(&mut w, b"WRLD", &self.world.to_bytes());
        let mut ents = Writer::new();
        ents.varint(self.entities.len() as u64);
        for (id, player) in &self.entities {
            ents.u32(*id);
            ents.put(player);
        }
        section(&mut w, b"ENTS", ents.bytes());
        if !self.water.is_empty() {
            let mut surr = Writer::new();
            surr.varint(self.water.len() as u64);
            for &m in &self.water {
                surr.f64(m);
            }
            section(&mut w, b"SURR", surr.bytes());
        }
        if !self.parked.is_empty() {
            section(&mut w, b"PARK", &park_bytes(&self.parked, self.world.dt()));
        }
        if !self.machines.is_empty() {
            section(&mut w, b"MACH", &machines::machine_bytes(&self.machines));
        }
        if !self.people.is_empty() {
            section(&mut w, b"PEOP", &people::people_bytes(&self.people));
        }
        if !self.ages.is_empty() {
            section(&mut w, b"AGES", &ages::ages_bytes(&self.ages));
        }
        if !self.items.is_empty() {
            section(&mut w, b"ITEM", &items::items_bytes(&self.items));
        }
        if !self.trees.is_empty() {
            section(&mut w, b"TREE", &trees::trees_bytes(&self.trees));
        }
        if !self.pits.is_empty() {
            section(&mut w, b"PITS", &pits::pits_bytes(&self.pits));
        }
        if !self.built.is_empty() {
            section(&mut w, b"BILT", &built::built_bytes(&self.built));
        }
        if !self.mech.is_empty() {
            section(&mut w, b"MECH", &mech::mech_bytes(&self.mech));
        }
        if !self.solids.is_empty() {
            section(&mut w, b"SOLI", &solids::solids_bytes(&self.solids));
        }
        if !self.hearths.is_empty() {
            section(&mut w, b"HOTS", &hots::hearths_bytes(&self.hearths));
        }
        if !self.slid_partners.is_empty() {
            section(&mut w, b"HTID", &slid_partners_bytes(&self.slid_partners));
        }
        w.finish()
    }

    /// A save from bytes of any version this game reads.
    ///
    /// # Errors
    /// If the bytes are no save, a later version's, or damaged.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SaveError> {
        match bytes.get(..8) {
            Some(m) if m == V1_MAGIC => from_v1(bytes),
            Some(m) if m == MAGIC => from_sections(bytes),
            _ => Err(SaveError::NotASave),
        }
    }
}

/// The sliding-pair gate's solid partners as `HTID` section bytes: per solid its id and its
/// partner ids (version 39; written only when a pair ever slid, empty otherwise).
fn slid_partners_bytes(pairs: &[(u32, Vec<u32>)]) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(pairs.len() as u64);
    for (id, partners) in pairs {
        w.u32(*id);
        w.varint(partners.len() as u64);
        for p in partners {
            w.u32(*p);
        }
    }
    w.finish()
}

/// Reads `HTID` section bytes back.
pub(super) fn slid_partners_from(bytes: &[u8]) -> Result<Vec<(u32, Vec<u32>)>, DecodeError> {
    let mut r = Reader::new(bytes);
    let n = r.count(1)?;
    let mut pairs = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        let id = r.u32()?;
        let m = r.count(1)?;
        let mut partners = Vec::with_capacity(m.min(4096));
        for _ in 0..m {
            partners.push(r.u32()?);
        }
        pairs.push((id, partners));
    }
    r.end()?;
    Ok(pairs)
}
