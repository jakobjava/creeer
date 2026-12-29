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
            + u64::from(!self.slid_partners.is_empty())
            + u64::from(!self.bond_drags.is_empty())
            + u64::from(!self.vices.is_empty());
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
        if !self.bond_drags.is_empty() {
            section(&mut w, b"BDRA", &bond_drags_bytes(&self.bond_drags));
        }
        if !self.vices.is_empty() {
            section(&mut w, b"VICE", &vices::vices_bytes(&self.vices));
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
/// partner ids (additive under save 38; written only when a pair ever slid, empty otherwise).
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

/// Each node bond's wind drag area as `BDRA` section bytes: per bond its stem and branch
/// entity ids and the drag area m² (sorted as the bonds are, by (stem, branch)).
fn bond_drags_bytes(drags: &[(u32, u32, f64)]) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(drags.len() as u64);
    for (stem, branch, area) in drags {
        w.u32(*stem);
        w.u32(*branch);
        w.f64(*area);
    }
    w.finish()
}

/// Reads `BDRA` section bytes back.
pub(super) fn bond_drags_from(bytes: &[u8]) -> Result<Vec<(u32, u32, f64)>, DecodeError> {
    let mut r = Reader::new(bytes);
    let n = r.count(1)?;
    let mut drags = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        let stem = r.u32()?;
        let branch = r.u32()?;
        let area = r.finite()?;
        drags.push((stem, branch, area));
    }
    r.end()?;
    Ok(drags)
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

fn from_sections(bytes: &[u8]) -> Result<Save, SaveError> {
    let mut r = Reader::new(bytes);
    r.raw(8)?;
    let version = r.u32()?;
    if version > VERSION {
        return Err(SaveError::Newer(version));
    }
    let (mut meta, mut edits, mut world, mut ents) = (None, None, None, None);
    let (mut surr, mut park, mut mach, mut peop) = (None, None, None, None);
    let (mut ages, mut item, mut tree, mut pit) = (None, None, None, None);
    let mut bilt = None;
    let mut mech_sec = None;
    let mut soli = None;
    let mut hots = None;
    let mut htid = None;
    let mut bdra = None;
    let mut vice = None;
    for _ in 0..r.count(5)? {
        let tag: [u8; 4] = r.raw(4)?.try_into().expect("four bytes");
        let body = r.bytes_with_length()?;
        match &tag {
            b"META" => meta = Some(body),
            b"EDIT" => edits = Some(body),
            b"WRLD" => world = Some(body),
            b"ENTS" => ents = Some(body),
            b"SURR" => surr = Some(body),
            b"PARK" => park = Some(body),
            b"MACH" => mach = Some(body),
            b"PEOP" => peop = Some(body),
            b"AGES" => ages = Some(body),
            b"ITEM" => item = Some(body),
            b"TREE" => tree = Some(body),
            b"PITS" => pit = Some(body),
            b"BILT" => bilt = Some(body),
            b"MECH" => mech_sec = Some(body),
            b"SOLI" => soli = Some(body),
            b"HOTS" => hots = Some(body),
            b"HTID" => htid = Some(body),
            b"BDRA" => bdra = Some(body),
            b"VICE" => vice = Some(body),
            _ => {} // a later version's: not needed here
        }
    }
    r.end()?;
    let missing = |what: &str| SaveError::Damaged(format!("no {what} section"));
    let mut m = Reader::new(meta.ok_or_else(|| missing("META"))?);
    let planet: String = m.get()?;
    let (tick, next_id) = (m.u64()?, m.u32()?);
    m.end()?;
    let edits = Edits::from_bytes(edits.ok_or_else(|| missing("EDIT"))?)
        .map_err(|e| SaveError::Damaged(e.0))?;
    let mut world = World::from_bytes_of(world.ok_or_else(|| missing("WRLD"))?, version)?;
    let mut e = Reader::new(ents.ok_or_else(|| missing("ENTS"))?);
    let entities = (0..e.count(5)?)
        .map(|_| {
            let id = e.u32()?;
            Ok((id, e.get::<Option<String>>()?))
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    e.end()?;
    if entities.len() != world.bodies.len() {
        return Err(SaveError::Damaged("entities and bodies disagree".into()));
    }
    let mut parked = match park {
        Some(bytes) => park_from(bytes, version)?,
        None => Vec::new(),
    };
    let parked_ids = parked.iter().flatten().map(|p| p.id);
    let mut ids: Vec<u32> = entities.iter().map(|e| e.0).chain(parked_ids).collect();
    ids.sort_unstable();
    if ids.windows(2).any(|w| w[0] == w[1]) || ids.last().is_some_and(|&last| last >= next_id) {
        return Err(SaveError::Damaged(
            "entity ids repeat or run past the next".into(),
        ));
    }
    let mut water = Vec::new();
    if let Some(body) = surr {
        let mut s = Reader::new(body);
        for _ in 0..s.count(8)? {
            let v = s.f64()?;
            water.push(v);
        }
        s.end()?;
    }
    let machines = match mach {
        Some(bytes) => machines::machines_from(bytes)?,
        None => Vec::new(),
    };
    let people = match peop {
        Some(bytes) => people::people_from(bytes, version)?,
        None => Vec::new(),
    };
    let ages = match ages {
        Some(bytes) => ages::ages_from(bytes)?,
        None => Vec::new(),
    };
    let items = item.map_or_else(
        || Ok(SavedItems::default()),
        |bytes| items::items_from(bytes, version),
    )?;
    let trees = tree.map_or_else(|| Ok(SavedTrees::default()), trees::trees_from)?;
    let pits = pit.map_or_else(|| Ok(Vec::new()), pits::pits_from)?;
    let built = bilt.map_or_else(|| Ok(Vec::new()), built::built_from)?;
    let mech = mech_sec.map_or_else(
        || Ok(SavedMech::default()),
        |bytes| mech::mech_from(bytes, version),
    )?;
    let solids = match soli {
        Some(b) => solids::solids_from(b, version),
        None => Ok(SavedSolids::default()),
    }?;
    solids.restore_surfaces(&mut world, &entities, &mut parked);
    // Version 35+: live hearth state. Older saves carry no section and
    // their sites rebuild from persisted bulks (the one migration site).
    let hearths = match hots {
        Some(b) => hots::hearths_from(b)?,
        None => Vec::new(),
    };
    // The sliding-pair gate's partners (optional `HTID`). Older saves carry no
    // section and load with the gate open (they never gated; the limit is the ADR's).
    let slid_partners = match htid {
        Some(b) => io::slid_partners_from(b)?,
        None => Vec::new(),
    };
    let bond_drags = match bdra {
        Some(b) => io::bond_drags_from(b)?,
        None => Vec::new(),
    };
    // Bench vices (`VICE`, version 41). Older saves carry no section and load with none.
    let vices = match vice {
        Some(b) => vices::vices_from(b)?,
        None => Vec::new(),
    };
    // A fallen person's segments are bodies of the world (a ragdoll is never parked).
    let live = |id: &u32| entities.iter().any(|e| e.0 == *id);
    if !people.iter().all(|p| p.parts.iter().all(live)) {
        return Err(SaveError::Damaged(
            "a fallen person's segments are not in the world".into(),
        ));
    }
    Ok(Save {
        planet,
        tick,
        next_id,
        edits,
        world,
        entities,
        water,
        parked,
        machines,
        people,
        ages,
        items,
        trees,
        pits,
        built,
        mech,
        solids,
        hearths,
        slid_partners,
        bond_drags,
        vices,
    })
}
