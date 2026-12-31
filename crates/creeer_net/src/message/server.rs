//! What the server sends a client.

pub use super::blow::{RefusalKind, StruckMember};
pub use super::inventory::{Inventory, ItemView, StoreView};
pub use super::plastic::Plastic;
pub use super::server_types::{Age, MachineView};
use super::{read_text, text};
use crate::entity::{EntityId, Kind, Matter};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// From the server to a client.
#[derive(Clone, Debug, PartialEq)]
pub enum ServerMessage {
    /// The answer to [`ClientMessage::Hello`].
    Welcome {
        /// The client's id.
        client: u64,
        /// Its avatar.
        avatar: EntityId,
        /// The server's tick now.
        tick: u32,
        /// Ticks per second.
        rate: u32,
        /// The planet the world stands on (its file in the data packs: `planets/home.ron`).
        planet: String,
    },
    /// Refused: why (the protocol differs, the server is full).
    Refused(String),
    /// An entity came into view: what it is.
    Spawn(EntityId, Kind),
    /// An entity left view (or the world).
    Despawn(EntityId),
    /// Terrain edits, as `creeer_terrain::edits` writes a log, the first of them the
    /// `first`-th edit of the world (a client joining gets the whole log); `in_place`: these
    /// replace those edits only, the rest kept (a dig spot's brush grown: G2.9).
    Edits {
        /// The index of the first edit.
        first: u64,
        /// The edits.
        log: Vec<u8>,
        /// Whether these replace those edits only.
        in_place: bool,
    },
    /// A structure deformed for good.
    Plastic(EntityId, Plastic),
    /// A snapshot (`snapshot.rs`).
    Snapshot(Vec<u8>),
    /// Every machine of the world and how it is run (F7.4): sent now and then, to every
    /// client (a machine nobody is near is abstract, beyond every client's view).
    Machines(Vec<MachineView>),
    /// The server's profile, to a client that asked for it (`ClientMessage::Profile`).
    Profile(super::ProfileReport),
    /// The player's own character as only the server knows it (G1.2): gas, health, down or
    /// not, pockets' load, parts hurt (shares, G1.9) — for HUD/prediction, every round.
    Own {
        gas: f64,
        health: f64,
        hurt: [f64; 4],
        fallen: bool,
        load: f64,
    },
    /// An entity's age (G1.3c): sent after its spawn, and when its rate or wear changes.
    Age(EntityId, Age),
    /// A character began a swing of the tool in its hand at network tick `at` (G1.4e): its
    /// blow falls when that swing's raise and downswing are done (`creeer_sim`'s one swing
    /// law, from the tool in hand), not a fixed wait.
    Swing(EntityId, u32),
    /// A swing's blow fell: who struck, what it landed on (none: ground, miss, or `member`),
    /// where, and whether it missed — the server's contact result, correcting the prediction.
    Blow {
        /// Who struck.
        who: EntityId,
        /// What the blow landed on (none: the ground, a miss, or `member`).
        on: Option<EntityId>,
        /// Where it landed, or where it swung at (world).
        at: DVec3,
        /// Whether it landed on nothing.
        missed: bool,
        /// The member it landed on when that is no entity (a standing tree's stem).
        member: Option<StruckMember>,
    },
    /// What the player carries (G1.6a, `creeer_sim::items`): their pockets, and the container
    /// they last looked into while it is in reach. Sent when it changes.
    Inventory(Inventory),
    /// Loose things picked up from the ground (G1.6c, `creeer_sim::scatter`), by id: no longer
    /// drawn. A client joining is told all, then each as it is taken.
    Taken(Vec<u64>),
    /// Why the player's last command was refused (G1.6: shown to them, so a refused act is not
    /// silent), and its kind: a refused strike stops its drawn swing short on the kind.
    Refusal(String, RefusalKind),
    /// Items laid at rest on the ground (G1.6: drawn and aimed at, no bodies); gone again by
    /// [`ServerMessage::Taken`].
    Laid(Vec<super::Laid>),
    /// What came of something the player did (G1.6: a flake came off, a tool was bound), told to
    /// them as the refusals are.
    Note(String),
    /// What an item body is (G1.6, [`super::ItemLook`]), sent after its spawn.
    Item(EntityId, Box<super::ItemLook>),
    /// Standing trees cut into or felled since last told (G1.7; everyone's, as the terrain is).
    Trees(Vec<super::TreeCut>),
    /// The reliable messages after it went with the snapshot of this network tick, so a
    /// client drawing the past changes what it draws at that tick, not before.
    Round(u32),
    /// Composable mechanical power primitives and belts in the world (G3.1, ADR-0045).
    Mech(super::MechNetState),
    /// One change to an editable solid (ADR-0057, rule e): the
    /// `SolidCut` bytes (as `creeer_sim::solid::codec` writes them) that
    /// took entity `entity` from revision `revision - 1` to `revision`.
    /// A client whose revision does not follow asks for the whole shape
    /// (`Command::WantSolid`) instead of applying it.
    SolidCut {
        entity: EntityId,
        revision: u32,
        cut: Vec<u8>,
    },
    /// What is new of the lines drawn on a solid (ADR-0134).
    Marks(super::Marks),
    /// What an entity the client has is made of now, its shape as told before (ADR-0167).
    Matter(EntityId, Matter),
    /// The working stance held for this player (bench view, ADR 00XX): its measured
    /// surface, or none when left/refused/moved out of. Owner only, on every change.
    Stance(Option<super::StanceView>),
    /// A percussion spark burst from a physical contact strike: world hit point (m),
    /// outward surface normal (unit), and spark thermal energy (J).
    Sparks {
        at: DVec3,
        normal: DVec3,
        energy_j: f64,
    },
}

/// A message of one part, after its tag.
fn tagged(w: &mut Writer, tag: u8, part: &impl Encode) {
    w.u8(tag);
    w.put(part);
}

impl Encode for ServerMessage {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Welcome {
                client,
                avatar,
                tick,
                rate,
                planet,
            } => {
                w.u8(0);
                w.u64(*client);
                w.put(avatar);
                w.u32(*tick);
                w.u32(*rate);
                text(w, planet);
            }
            Self::Refused(why) => {
                w.u8(1);
                text(w, why);
            }
            Self::Spawn(id, kind) => {
                w.u8(2);
                w.put(id);
                w.put(kind);
            }
            Self::Despawn(id) => {
                w.u8(3);
                w.put(id);
            }
            Self::Edits {
                first,
                log,
                in_place,
            } => {
                w.u8(4);
                w.varint(*first);
                w.bytes_with_length(log);
                w.u8(u8::from(*in_place));
            }
            Self::Plastic(id, plastic) => {
                w.u8(5);
                w.put(id);
                w.put(plastic);
            }
            Self::Machines(list) => {
                w.u8(7);
                w.varint(list.len() as u64);
                for m in list {
                    w.u32(m.id);
                    w.put(&m.at);
                    w.u8(m.mode);
                    w.f64(m.water);
                    w.f64(m.hydrogen);
                    w.f64(m.time);
                }
            }
            Self::Profile(report) => {
                w.u8(8);
                w.put(report);
            }
            Self::Own {
                gas,
                health,
                hurt,
                fallen,
                load,
            } => {
                w.u8(9);
                w.f64(*gas);
                w.f64(*health);
                for h in hurt {
                    w.f64(*h);
                }
                w.put(fallen);
                w.f64(*load);
            }
            Self::Snapshot(bytes) => {
                w.u8(6);
                w.raw(bytes);
            }
            Self::Age(id, age) => {
                w.u8(10);
                w.put(id);
                w.f64(age.exposure);
                w.f64(age.rate);
                w.u32(age.at);
                w.f64(age.wear);
            }
            Self::Swing(id, at) => {
                w.u8(11);
                w.put(id);
                w.u32(*at);
            }
            Self::Blow {
                who,
                on,
                at,
                missed,
                member,
            } => {
                w.u8(21);
                w.put(who);
                w.put(on);
                w.put(at);
                w.u8(u8::from(*missed));
                w.put(member);
            }
            Self::Inventory(inventory) => {
                w.u8(12);
                w.put(inventory);
            }
            Self::Taken(ids) => {
                w.u8(13);
                w.varint(ids.len() as u64);
                for id in ids {
                    w.u64(*id);
                }
            }
            Self::Refusal(why, kind) => {
                w.u8(14);
                text(w, why);
                w.put(kind);
            }
            Self::Laid(laid) => tagged(w, 15, laid),
            Self::Note(note) => {
                w.u8(16);
                text(w, note);
            }
            Self::Item(id, look) => {
                w.u8(17);
                w.put(id);
                w.put(look.as_ref());
            }
            Self::Trees(cuts) => {
                w.u8(18);
                w.put(cuts);
            }
            Self::Round(tick) => {
                w.u8(19);
                w.u32(*tick);
            }
            Self::Mech(mech) => tagged(w, 20, mech),
            Self::SolidCut {
                entity,
                revision,
                cut,
            } => {
                w.u8(22);
                w.put(entity);
                w.u32(*revision);
                w.bytes_with_length(cut);
            }
            Self::Marks(marks) => tagged(w, 25, marks),
            Self::Matter(id, matter) => {
                tagged(w, 26, id);
                w.put(matter);
            }
            Self::Stance(stance) => tagged(w, 23, stance),
            Self::Sparks {
                at,
                normal,
                energy_j,
            } => {
                w.u8(24);
                w.put(at);
                w.put(normal);
                w.f64(*energy_j);
            }
        }
    }
}

impl Decode for ServerMessage {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match r.u8()? {
            0 => Self::Welcome {
                client: r.u64()?,
                avatar: r.get()?,
                tick: r.u32()?,
                rate: r.u32()?,
                planet: read_text(r)?,
            },
            1 => Self::Refused(read_text(r)?),
            2 => Self::Spawn(r.get()?, r.get()?),
            3 => Self::Despawn(r.get()?),
            4 => Self::Edits {
                first: r.varint()?,
                log: r.bytes_with_length()?.to_vec(),
                in_place: r.u8()? == 1,
            },
            5 => Self::Plastic(r.get()?, r.get()?),
            6 => Self::Snapshot(r.raw(r.remaining())?.to_vec()),
            7 => {
                let mut list = Vec::new();
                for _ in 0..r.count(41)? {
                    list.push(MachineView {
                        id: r.u32()?,
                        at: r.get()?,
                        mode: r.u8()?,
                        water: r.f64()?,
                        hydrogen: r.f64()?,
                        time: r.f64()?,
                    });
                }
                Self::Machines(list)
            }
            8 => Self::Profile(r.get()?),
            9 => Self::Own {
                gas: r.finite()?,
                health: r.finite()?,
                hurt: [r.finite()?, r.finite()?, r.finite()?, r.finite()?],
                fallen: r.get()?,
                load: r.finite()?,
            },
            10 => Self::Age(
                r.get()?,
                Age {
                    exposure: r.finite()?,
                    rate: r.finite()?,
                    at: r.u32()?,
                    wear: r.finite()?,
                },
            ),
            11 => Self::Swing(r.get()?, r.u32()?),
            21 => Self::Blow {
                who: r.get()?,
                on: r.get()?,
                at: r.get()?,
                missed: r.u8()? == 1,
                member: r.get()?,
            },
            12 => Self::Inventory(r.get()?),
            13 => Self::Taken(
                (0..r.count(8)?)
                    .map(|_| r.u64())
                    .collect::<Result<_, _>>()?,
            ),
            14 => Self::Refusal(read_text(r)?, r.get()?),
            15 => Self::Laid(r.get()?),
            16 => Self::Note(read_text(r)?),
            17 => Self::Item(r.get()?, Box::new(r.get()?)),
            18 => Self::Trees(r.get()?),
            19 => Self::Round(r.u32()?),
            20 => Self::Mech(r.get()?),
            22 => Self::SolidCut {
                entity: r.get()?,
                revision: r.u32()?,
                cut: r.bytes_with_length()?.to_vec(),
            },
            23 => Self::Stance(r.get()?),
            24 => Self::Sparks {
                at: r.get()?,
                normal: r.get()?,
                energy_j: r.finite()?,
            },
            25 => Self::Marks(r.get()?),
            26 => Self::Matter(r.get()?, r.get()?),
            _ => return Err(r.error("unknown server message")),
        })
    }
}
