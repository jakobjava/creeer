//! Saves: a world on a planet as a file, and earlier versions read as they are now.
//!
//! **Version 39** (heat inward sliding-pair gate): as 38, plus optional `HTID` — each solid
//! that slid against solids since it last equilibrated, and those partners (the `heat_inward`
//! gate, server bookkeeping; no protocol change, nothing replicated). Older saves carry none
//! and load with the gate open (pre-39 worlds never gated).
//! **Version 38** (GS-9 rooted materialisation): as 37, plus trailing `TREE` roots (tree, rooted compound root entity, last notch height (m), root anchor in the root piece frame (m)) so a touched standing stem comes back as the rooted compound it was played on; `TREE` cuts and the `SOLI` standing specs are written empty (a standing stem's shape rides `SOLI` bodies like every solid's) and `TREE` trunks writes 0 (no static trunk tail any more). Older saves' standing specs and cut summaries migrate at load into rooted compounds (the one migration place, server `persist`).
//! **Version 37** (GS-13 powered heads): as 36, plus each `MECH` `Saw` trails its tooth pitch (m) and head material id, each `Cam` its hammer head's material id (protocol 62; entered 36/61 on the branch above g3's 35/60, renumbered at merge above g3's 36/61 -- g3's 36 is fire step 9's `HOTS`, gate `>= 37`). Older heads were catalogue hardened steel at the reference pitch, read as such.
//! **Version 36** (fire step 9): as 35, plus optional `HOTS` — each live hearth's exact continuation state by bed entity (`save/hots.rs`); older saves carry none and rebuild from bulks (no protocol change; renumbered from branch 35 above g3's GS-3 35).
//! **Version 35** (GS-3 edge-from-held-pose): as 34, minus each `PEOP` person's trailing blade byte (`TurnBlade` deleted; v18..34 read and discard it, `hurt` unchanged; entered as 32/55 on the branch, renumbered at merge above g3's 34/58).
//! **Version 34** (G3.2 S6 alloy castings): as 33, plus each `SOLI` spec trails alloy composition/cooling rate (spec codec, protocol 58; entered as 33/56, renumbered above g3's 33/57, gate `>= 34`). Older specs decode empty/zero.
//! **Version 33** (GS-7 bond fields): as 32, plus each `Bond` in a `SOLI` spec trails its anchor points, carried mass and drag area (spec codec,
//! protocol 57, renumbered at merge above g3's 56). Older bonds decode anchors at their centroid, zeros else.
//! **Version 32** (marks on solids): as 31, plus each `SOLI` spec trails its face marks (spec
//! codec) and the item codec gains a marking point (tag 5). Older specs decode with empty marks.
//! **Version 31** (W3-7 compounds, renumbered above g3's 30): as 30, plus trailing node-bond/foliage/pose/hinge records in `TREE`, read by trailing bytes.
//! **Version 30** (audit-mech m4/M1): as 29, plus each `MECH` part trails its winch's hooked
//! structure node and its cam's peak lift since the last drop. Older hooks meant joint 0 and read
//! as such; an older cam rebuilds its peak by turning (which can only understate a first strike,
//! never invent one). The wire hook command is unchanged, so the protocol stays 53.
//! **Version 29** (g3-gate-mount): as 28, plus `MECH` gains the crank-slider
//! mounting datum (`CrankPin` tag 8, `Slider` tag 9, trailing element state
//! tag 5; older `MECH` sections carry neither). Renumbered at merge (first
//! took 27; pool 27/rotor 28 meanwhile): datum reads by tags, gates `>= 27`/`>= 28`.
//! **Version 28** (g3-rotor-flow): as 27, plus each `MECH` `Blades` kind trails
//! its rotor geometry; older rotors were all sails. (Renumbered at merge;
//! rotor gate `>= 28`, pool gate stays `>= 27`.)
//! **Version 27** (G3.2 metal S1): as 26, plus each `Bulk` trails its solid
//! fraction (protocol 52); older bulks read all solid (nothing was molten).
//! Merged above g3's 26; the codec gates on literal `>= 27`, not `VERSION`.
//! **Version 26** (G3.2 steps 0-1): as 25, plus each `SOLI` spec trails its
//! heat state (spec codec, protocol 51); older specs decode cold/dry. (First
//! took 25 above g3's 24; renumbered 26 at merge, gate `>= 26`.)
//! **Version 25** (fix-mech): as 24, plus trailing `MECH` element drivetrain
//! state (older sections end at the revision), each belt's loop length (older
//! belts size from the span), each host's mount node (older: node 0). First
//! took 22/24; W3-10 took 24 at the merge, so mech gates are `>= 25`.
//! **Version 24** (W3-10 `beam-cut`): as 23, plus `SOLI` trails each built
//! structure's part solids (shapes, element lists, virgin profiles), so a
//! notched member comes back with its notch. Older saves rebuild virgin
//! part solids at load (partial cuts were never saved under the counter).
//! **Version 23** (failing-tests on W3-4): as 22, plus cylinder statics in `WRLD`
//! (tag 3; older read as they are), friction anchors unified (tag 1; older tag-0
//! reads zero offset). First took 22; W3-4 took 22 at merge, renumbered 23: pith
//! from any version >= 21, item tags as they come, cylinder statics by tag. (A
//! hull-static tag briefly reserved here was removed before any save held it.)
//! **Version 22** (W3-4): as 21, plus the item codec gains `WorkingEnd::Point`, tag 4
//! — additive, so versions to 20 still load; the bump makes a newer save refuse
//! cleanly in an older game rather than misread.
//! **Version 21** (one-tree-look): as 20, plus each stem solid's pith axis in `SOLI`
//! (older specs derive it).
//! **Version 20** (G3.1): as 19, plus each `SOLI` spec's trailing external bonds (ADR-0059).
//! **Version 19**: as 18, plus a joint's batches of fasteners in `WRLD` (each batch's withdrawal and the joint's draw when it was driven: driven into a drawn joint it is undrawn, and a save must resume it so; before, one batch drawn from the start).
//! **Version 18** (G3.1): as 17, plus optional `SOLI` (each solid's current shape, so an edited log comes back cuttable; ADR-0057); `PEOP` gains `hurt`/`blade_turned`.
//! **Version 17** (G3.1): as 16 (no section change; the bump marks the
//! `SolidCut::Plane` extent encoding change — oriented rectangles replace scalar-radius squares, the codec still decodes the old flag, ADR-0052).
//! **Version 16** (G3.1): as 15, plus optional `MECH` (`crate::mech_world`; `save/mech.rs`) — without it every machine vanished on load.
//! **Version 15**: as 14 (no format change). **14** (G2.3): + `BILT` built structures.
//! **13** (G2.0): as 12, friction anchors keep their ground bump's inset (`WRLD`, ADR-0024).
//! **12** (G1.5): + `PITS` dug-not-cut spots. **11** (G1.7): + `TREE` (`crate::trees`).
//! **10** (G1.6a): + `ITEM`. **9** (G1.3c): + `AGES`. **8** (G1): `WRLD` keeps joints
//! (ADR-0022), + `PEOP` people (G1.2d, ADR-0023). **7** (F7): + `MACH` abstract machines.
//! **6** (F7): + `PARK` parked bodies (`crate::lod`, island order, per body id/avatar/water).
//! **5** (F6): `WRLD` keeps contacts' held elastic energy. **4**: structure solver's last
//! loads/torques. **3**: a member's thermal elongation after its plastic strain.
//!
//! **Version 2** (F5): the signature `CREEERSV`, the version (u32, little-endian), then
//! sections, each a four-letter tag and its bytes with their length:
//!
//! - `META`: the planet's file in the data packs (`planets/home.ron`), the tick, and
//!   the next entity id to hand out;
//! - `EDIT`: the terrain's edits, as `creeer_terrain::edits` writes a log;
//! - `WRLD`: the physics world (`creeer_physics::world::save`);
//! - `ENTS`: for each body of the world in its order, its entity id, and whose avatar it is
//!   if it is one (the player's name: they get it back when they come again).
//! - `SURR` (F6.6, optional): water moving with each floating shape; without it, still.
//!
//! Unknown sections are skipped; a needed-but-missing section is an error.
//!
//! **Version 1** (F3): edit log alone (`CREEDITS`): a world on the reference planet.

use creeer_math::codec::{DecodeError, Reader, Writer};
use creeer_physics::world::{Body, World};
use creeer_terrain::edits::Edits;

mod ages;
mod built;
mod hots;
mod io;
mod items;
mod machines;
mod mech;
mod park;
mod people;
mod pits;
pub use built::SavedBuilt;
pub use hots::SavedHearth;
pub mod solids;
pub use solids::SavedSolids;
mod trees;
pub use items::SavedItems;
pub use machines::SavedMachine;
pub use mech::SavedMech;
use park::{park_bytes, park_from};
pub use people::SavedPerson;
pub use trees::SavedTrees;

/// The version this game writes (39: heat inward gate on 38; see header).
pub const VERSION: u32 = 39;
/// The signature of a save.
const MAGIC: &[u8; 8] = b"CREEERSV";
/// The signature of a version 1 save (an edit log).
const V1_MAGIC: &[u8; 8] = b"CREEDITS";
/// The planet a version 1 save is of (the F3 sandbox had only it).
pub const V1_PLANET: &str = "planets/home.ron";

/// What a save holds.
#[derive(Clone, Debug)]
pub struct Save {
    /// The planet's data file.
    pub planet: String,
    /// The server's tick.
    pub tick: u64,
    /// The next entity id to hand out.
    pub next_id: u32,
    /// The terrain's edits.
    pub edits: Edits,
    /// The physics world, without its ground.
    pub world: World,
    /// For each body of `world`: its entity id, and the player whose avatar it is.
    pub entities: Vec<(u32, Option<String>)>,
    /// The water moving with each floating shape (`creeer_sim::surroundings`; none: still).
    pub water: Vec<f64>,
    /// The islands parked far from every player (`crate::lod`).
    pub parked: Vec<Vec<ParkedBody>>,
    /// The world's machines (`crate::abstraction`).
    pub machines: Vec<SavedMachine>,
    /// Players' characters as people (`crate::character`): health, a fallen one's ragdoll.
    pub people: Vec<SavedPerson>,
    /// Each entity's age (`crate::ageing`), in order of their ids.
    pub ages: Vec<(u32, crate::ageing::Weathering)>,
    /// The items (`crate::items`): bodies that are items, and avatars' pockets.
    pub items: SavedItems,
    /// What was done to the trees (`crate::trees`).
    pub trees: SavedTrees,
    /// What was dug and not yet cut from the terrain, by spot: where (m) and how much (m³).
    pub pits: Vec<(creeer_math::glam::DVec3, f64)>,
    /// What each built structure is made of (version 13, G2.3).
    pub built: Vec<SavedBuilt>,
    /// The mounted mechanical primitives (version 16, G3.1).
    pub mech: SavedMech,
    /// Each solid's current shape (version 18, G3.1).
    pub solids: SavedSolids,
    /// Each live hearth's exact continuation state (version 35).
    pub hearths: Vec<SavedHearth>,
    /// The sliding-pair gate's solid partners (version 39, optional `HTID`): a solid's
    /// partners since it last equilibrated, kept so a hot pair that still touches after a
    /// load keeps its dissipated work in the surfaces until the pair separates
    /// (`world/heat_inward.rs`); older saves carry none and rebuild cold-gated.
    pub slid_partners: Vec<(u32, Vec<u32>)>,
}

/// A body parked far from every player, with what the world keeps of it.
#[derive(Clone, Debug)]
pub struct ParkedBody {
    pub id: u32,
    pub player: Option<String>,
    pub body: Body,
    pub water: Vec<f64>,
}

/// Why a file could not be read as a save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// It is no save.
    NotASave,
    /// It is a save of a later version than this game reads.
    Newer(u32),
    /// It is damaged (where and how).
    Damaged(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotASave => f.write_str("not a save"),
            Self::Newer(v) => write!(
                f,
                "saved by a later game (version {v}; this one reads up to {VERSION})"
            ),
            Self::Damaged(why) => write!(f, "damaged save: {why}"),
        }
    }
}

impl std::error::Error for SaveError {}

impl From<DecodeError> for SaveError {
    fn from(e: DecodeError) -> Self {
        Self::Damaged(e.to_string())
    }
}

fn section(w: &mut Writer, tag: &[u8; 4], bytes: &[u8]) {
    w.raw(tag);
    w.bytes_with_length(bytes);
}

fn from_v1(bytes: &[u8]) -> Result<Save, SaveError> {
    let edits = Edits::from_bytes(bytes).map_err(|e| SaveError::Damaged(e.0))?;
    Ok(Save {
        planet: V1_PLANET.to_owned(),
        tick: 0,
        next_id: 1,
        edits,
        world: World::new(1.0 / 60.0),
        entities: Vec::new(),
        water: Vec::new(),
        parked: Vec::new(),
        machines: Vec::new(),
        people: Vec::new(),
        ages: Vec::new(),
        items: SavedItems::default(),
        trees: SavedTrees::default(),
        pits: Vec::new(),
        built: Vec::new(),
        mech: SavedMech::default(),
        solids: SavedSolids::default(),
        hearths: Vec::new(),
        slid_partners: Vec::new(),
    })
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
            water.push(s.f64()?);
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
    // Version 39+: the sliding-pair gate's partners. Older saves carry no section
    // and load with the gate open (they never gated; the limit is the ADR's).
    let slid_partners = match htid {
        Some(b) => io::slid_partners_from(b)?,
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
    })
}

#[cfg(test)]
mod ages_tests;
#[cfg(test)]
mod decoded;
#[cfg(test)]
mod joint_tests;
#[cfg(test)]
mod machine_tests;
#[cfg(test)]
#[path = "save/mech_tests.rs"]
mod mech_fixture_tests;
#[cfg(test)]
mod test_avatar;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod v19_tests;
#[cfg(test)]
mod v23_tests;
#[cfg(test)]
mod v24_tests;
#[cfg(test)]
mod v25_tests;
#[cfg(test)]
mod v26_tests;
#[cfg(test)]
mod v29_tests;
#[cfg(test)]
mod v30_tests;
#[cfg(test)]
mod v32_tests;
#[cfg(test)]
mod v34_tests;
#[cfg(test)]
mod v36_tests;
