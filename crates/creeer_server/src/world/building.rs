//! Building by hand (G2.3, `docs/milestones/done/g2-plan.md`, ADR-0033): two parts touching are fastened where
//! the player points, with a fastener of the catalogue (`data/fasteners.ron`), after the time
//! it takes. Fastened, they are one structure (`building_parts.rs`): a part's item becomes a
//! member, its fastenings joints with laws from the fasteners and the parts' woods.
//!
//! Survival: a lashing takes a bast strip from the pockets; nails need iron and pegs a bored
//! hole, which come with G3, so they are a creative server's. Nothing snaps, previews or
//! undoes (plan.md, principle 13): a part is fastened where it lies. A part touching a standing
//! tree's trunk is fastened to the tree alike (G2.9, `tree_joints.rs`).

use super::*;
use creeer_building::fasteners::{Fastener, Kind, problems};
use creeer_materials::MaterialTable;
use creeer_sim::items::Item;
use crossing::Against;
use std::collections::BTreeMap;

#[path = "building_bind.rs"]
mod bind;
#[path = "building_crossing.rs"]
pub(super) mod crossing;
#[cfg(test)]
#[path = "building_crossing_tests.rs"]
mod crossing_tests;
#[path = "building_held.rs"]
mod held;
#[path = "building_nails.rs"]
mod nails;
pub(super) use nails::plain_refusal;

/// Ticks a second.
const TICKS: f64 = 60.0;
/// How far from the point aimed at two parts may touch to be fastened there (m): faces lying on
/// each other touch over their whole overlap, its contact's point anywhere in it.
pub(super) const NEAR: f64 = 0.3;
/// A gap two parts may have and still be fastened (m: as near as a nail or a lashing draws them
/// together; a part resting on another rocks by millimetres, and 1 cm left a beam on two posts
/// 1.6 cm apart in height nailed to one only, G2.10).
pub(super) const TOUCHING: f64 = 0.03;

/// What is being built, and what was.
#[derive(Debug, Default)]
pub(super) struct Building {
    pub(super) fasteners: Vec<Fastener>,
    pub(super) materials: Option<MaterialTable>,
    /// Each built structure: what it is made of.
    pub(super) built: BTreeMap<EntityId, Built>,
    /// Each built structure's part solids (W3-10): the truth its members
    /// are cut on, one per part.
    pub(super) part_solids: BTreeMap<EntityId, Vec<super::building_part_solid::PartSolid>>,
    /// Fastenings under way, by the player at work.
    pub(super) under_way: BTreeMap<EntityId, UnderWay>,
    /// Bindings under way (GS-14), by the player at work: the contact a
    /// `Work::Bind` queue entry was begun from (its point rides in
    /// `UnderWay.at`; direction and bast mass ride here, keyed alike and
    /// entered/removed with it).
    pub(super) binds: BTreeMap<EntityId, BindContact>,
    /// How a player drives nails (`data/hammering.ron`'s first), the nails being driven (by
    /// player: begun at which tick, how many blows), and the blows landed not yet told (G2.11).
    pub(super) hammering: Option<creeer_building::hammering::Hammering>,
    pub(super) hammer: BTreeMap<EntityId, (u64, u32)>,
    pub(super) blows: Vec<(EntityId, DVec3)>,
    /// The players holding a part they nailed while holding it: their hands keep it still
    /// where it is until they let go (`building_held.rs`).
    pub(super) pinned: std::collections::BTreeSet<EntityId>,
}

/// A built structure's record: the items its parts and fasteners were (for salvage, G2.6),
/// and each element's wood (an engineering material's id; none for a joint).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Built {
    pub(super) items: Vec<Item>,
    pub(super) woods: Vec<Option<String>>,
}

/// Work under way on a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Work {
    /// Fastening it to what it touches (G2.3).
    Fasten,
    /// Tacking it with a lashing's first turns while one hand holds it (G2.10).
    Tack,
    /// Drawing the rest of a tacked lashing's turns, both hands free (G2.10).
    Finish,
    /// Taking a joint of it apart (G2.6).
    Undo,
    /// Backfilling round it where it stands in a hole (G2.4).
    Post,
    /// Winding bast about a head on a haft in the hands (GS-14).
    Bind,
}

/// A head a binding contact aims at: a body, or a thing lying loose by its id.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum BindHead {
    Body(EntityId),
    Lying(u64),
}

/// The contact a binding under way was begun from (GS-14): the haft in the
/// hands, the head aimed at, the contact direction (the haft's axis in the
/// world, unit), and the bast to wind by mass (kg) from the pockets, of its
/// material by law. The point is the queue entry's `at`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BindContact {
    pub(super) haft: EntityId,
    pub(super) head: BindHead,
    pub(super) direction: DVec3,
    pub(super) bast_material: String,
    pub(super) bast_kg: f64,
}

/// A fastening under way: the part aimed at, where, with which fastener, done at which tick.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct UnderWay {
    pub(super) part: EntityId,
    /// Where (the world's frame: parts settle by millimetres while the work goes on, and a part
    /// made a structure meanwhile has another node 0, so a point in its frame went astray).
    pub(super) at: DVec3,
    pub(super) fastener: usize,
    pub(super) done: u64,
    /// What is being done.
    pub(super) work: Work,
}

impl Building {
    pub(super) fn from_data(data: &creeer_data::Data) -> Self {
        let materials = MaterialTable::from_data(data).ok();
        // A data pack nobody validated must not load a fastener no joint can be made with
        // (its law would only be refused, or worse, met in the solver): offending entries
        // are dropped here, the rest of the pack loads as it did.
        let fasteners: Vec<Fastener> = match &materials {
            Some(m) => Fastener::all(data)
                .unwrap_or_default()
                .into_iter()
                .filter(|f| {
                    let wrong = problems(std::slice::from_ref(f), m);
                    if !wrong.is_empty() {
                        eprintln!("fasteners: dropped {}", wrong.join("; "));
                    }
                    wrong.is_empty()
                })
                .collect(),
            None => Fastener::all(data).unwrap_or_default(),
        };
        Self {
            fasteners,
            materials,
            // As the fasteners above: offending hammering entries are dropped
            // at load (named), the first surviving one is the player's.
            hammering: (creeer_building::hammering::Hammering::all(data).ok())
                .and_then(creeer_building::hammering::first_usable),
            ..Self::default()
        }
    }
}

impl ServerWorld {
    /// Player `by` begins fastening the parts touching nearest `at` on `part` with one of
    /// `fastener` (none named: the one they reach for, `nailing.rs`): refused unless they can
    /// (the parts, the fastener and their hands). A part in their hands is fastened where it
    /// touches another nearest `at` (G2.11: the crosshair rests it there).
    pub(super) fn begin_fastening(
        &mut self,
        by: EntityId,
        part: EntityId,
        at: DVec3,
        fastener: &str,
    ) -> Result<(), String> {
        // A head aimed at while a haft is in the hands, wound with bast, is
        // a binding contact (GS-14, `building_bind.rs`), not a structure
        // fastening: it takes the same timed queue and ends in the
        // bind-split assembly. Refused bindings name geometry and law.
        if let Some(begun) = self.try_bind_contact(by, BindHead::Body(part), at, fastener) {
            return begun;
        }
        // In the hands, it is nailed where the crosshair rests it against something (the nail
        // where aimed, a second beside the first), or else where it touches nearest.
        let at = match self.carried(by) {
            Some(held) if held == part => (self.nearest_touch(part, at))
                .filter(|t| (*t - at).length() > NEAR)
                .unwrap_or(at),
            _ => at,
        };
        let k = if fastener.is_empty() {
            self.touching_at(part, at)?;
            self.reach_for(by, part, at)?
        } else {
            (self.building.fasteners.iter())
                .position(|f| f.name == fastener)
                .ok_or_else(|| format!("no fastener {fastener}"))?
        };
        let work = self.fastening_work(part, at, k)?;
        let whole = &self.building.fasteners[k];
        let tack = whole.tacked().and_then(|t| t.seconds).unwrap_or(0.0);
        let (driving, blows) = self.fastening_time(by, k, part, at);
        let whole = &self.building.fasteners[k];
        // A nail that would not hold there is refused now, in the player's words, not after its
        // blows (the parts' thicknesses along it: `crossing.rs`).
        // (A hinge is no nail: its refusals come with its strip, when it is made.)
        if work == Work::Fasten && !whole.is_hinge() {
            self.would_nail(by, part, at, k)?;
        }
        let (seconds, doing) = match work {
            Work::Tack => (tack, "tacking".to_owned()),
            Work::Finish => (driving - tack, "finishing the lashing".to_owned()),
            _ if blows > 0 => (driving, format!("nailing ({}, {blows} blows)", whole.name)),
            _ => (driving, format!("fastening ({})", whole.name)),
        };
        if work != Work::Finish {
            // (A tack's strip was taken when it was made.)
            self.fastener_at_hand(by, k)?;
        }
        // (Validated under ten minutes: a few thousand ticks.)
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let done = self.tick + (seconds * TICKS).ceil() as u64;
        self.building.under_way.insert(
            by,
            UnderWay {
                part,
                at,
                fastener: k,
                done,
                work,
            },
        );
        self.building.hammer.insert(by, (self.tick, blows));
        self.note(by, format!("{doing}: {seconds:.1} s"));
        Ok(())
    }

    /// The part touching `part` nearest `at`, and the point between them.
    pub(super) fn touching_part(
        &self,
        part: EntityId,
        at: DVec3,
    ) -> Result<(EntityId, DVec3), String> {
        let i = self.index(part).ok_or("that part is gone")?;
        self.part_geometry(part)?;
        let touches = self.world.touching(i, TOUCHING);
        let (other, point) = touches
            .iter()
            .filter_map(|t| t.other.map(|(j, _)| (j, t.point)))
            .filter(|(j, p)| *j != i && (*p - at).length() < NEAR)
            .min_by(|x, y| (x.1 - at).length().total_cmp(&(y.1 - at).length()))
            .ok_or("nothing touches it there to fasten to")?;
        let id = self.ids[other];
        self.part_geometry(id)
            .map_err(|e| format!("what it touches: {e}"))?;
        Ok((id, point))
    }

    /// Whether `by` has fastener `k` at hand: on a creative server always; in survival a
    /// lashing's strip in the pockets, and no nails or pegs before G3.
    pub(super) fn fastener_at_hand(
        &self,
        by: EntityId,
        k: usize,
    ) -> Result<Option<(usize, usize)>, String> {
        if self.creative {
            return Ok(None);
        }
        match self.building.fasteners[k].kind {
            // A hinge's strap is bast too: the same strip from the pockets.
            Kind::Lashing { .. } | Kind::Hinge { .. } => (self.find_pocket_strip(by))
                .map(Some)
                .ok_or_else(|| "a lashing needs a strip of bast in your pockets".into()),
            Kind::Nail { .. } => Err("you have no nails: they need iron (G3)".into()),
            Kind::Peg { .. } => Err("a peg needs a bored hole: no auger yet (G3)".into()),
        }
    }

    /// Each tick: fastenings whose time is up are made, if their maker still reaches the
    /// parts and the parts still touch; told either way.
    pub(super) fn fastenings_due(&mut self) {
        self.blows_now();
        let due: Vec<(EntityId, UnderWay)> = (self.building.under_way.iter())
            .filter(|(_, u)| u.done <= self.tick)
            .map(|(by, u)| (*by, u.clone()))
            .collect();
        for (by, u) in due {
            self.mark_compound_dirty(u.part);
            self.building.under_way.remove(&by);
            self.building.hammer.remove(&by);
            if u.work == Work::Bind {
                let note = match self.bind_due(by, &u) {
                    Ok(done) => done,
                    Err(why) => format!("not done: {why}"),
                };
                self.note(by, note);
                continue;
            }
            let undone = match u.work {
                Work::Fasten | Work::Tack => None,
                Work::Finish => Some(self.finish_due(by, &u).map(|()| "lashed fast")),
                Work::Undo => Some(self.unfasten_due(by, &u).map(|()| "taken apart")),
                Work::Post => Some(self.post_due(by, &u).map(|()| "set in the ground")),
                Work::Bind => Some(Err("no binding contact".into())),
            };
            if let Some(outcome) = undone {
                let note = outcome.map_or_else(|why| format!("not done: {why}"), str::to_owned);
                self.note(by, note);
                continue;
            }
            let outcome = self.fasten_due(by, &u);
            let note = match outcome {
                Ok(()) if u.work == Work::Tack => format!(
                    "tacked with {}: let go, then J again to finish it",
                    self.building.fasteners[u.fastener].name
                ),
                Ok(()) => format!("fastened with {}", self.building.fasteners[u.fastener].name),
                Err(why) => format!("not fastened: {why}"),
            };
            self.note(by, note);
        }
    }

    fn fasten_due(&mut self, by: EntityId, u: &UnderWay) -> Result<(), String> {
        self.index(u.part).ok_or("that part is gone")?;
        let at = u.at;
        self.within_reach(by, at)?;
        let (other, point) = self.touching_at(u.part, at)?;
        let from = self.fastener_at_hand(by, u.fastener)?;
        let whole = &self.building.fasteners[u.fastener];
        let fastener = match u.work {
            Work::Tack => whole.tacked().ok_or("it cannot be tacked")?,
            _ => whole.clone(),
        };
        // One fastener where it is aimed (G2.11, the user: "they choose where nails go and how
        // many"; G2.10's one J nailing every crossing a held part touched is gone). In the hands
        // still, it is a joint at its last blow and the hands hold on, still where it is, for
        // another (`building_held.rs`: let go after one nail, a beam pivoted on it and slid off
        // the other post's narrow top, G2.10; made joints only as the hands let go, nothing held
        // it between nails, G2.11).
        // What the hands hold is one of the two (aimed at it, or at what it rests on).
        let held = self
            .carried(by)
            .is_some_and(|h| h == u.part || matches!(other, Against::Part(id) if id == h));
        match other {
            // A hinge joins two parts along their strip, held or not (`building_hinge.rs`).
            Against::Part(id) if fastener.is_hinge() => {
                self.fasten(u.part, id, point, &fastener)?;
                self.hands_off(&[u.part, id]);
            }
            _ if fastener.is_hinge() => {
                return Err("a hinge joins two parts touching along a strip".into());
            }
            Against::Part(_) | Against::Itself(..) if held => {
                self.drive_held(by, (u.part, other, point), &fastener, at)?;
            }
            Against::Part(id) => {
                let c = self.crossing(Some(by), u.part, other, point)?;
                self.drive(u.part, &c, &fastener, at)?;
                self.hands_off(&[u.part, id]);
            }
            Against::Itself(..) => {
                let c = self.crossing(Some(by), u.part, other, point)?;
                self.drive(u.part, &c, &fastener, at)?;
                self.hands_off(&[u.part]);
            }
            Against::Stem(tree) => {
                self.fasten_to_stem(u.part, tree, point, &fastener)?;
                self.hands_off(&[u.part]);
            }
        }
        if let Some((pocket, k)) = from {
            let item = self.change_pockets(by, |p| p[pocket].take(k));
            if let (Some(item), Some(b)) = (item, self.building.built.get_mut(&u.part)) {
                b.items.push(item);
            }
        }
        Ok(())
    }
}

impl ServerWorld {
    /// Whether `at` is within reach of avatar `by`'s hands now.
    pub(super) fn within_reach(&self, by: EntityId, at: DVec3) -> Result<(), String> {
        let i = self.index(by).ok_or("no such avatar")?;
        let centre = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, centre);
        let far = (at - creeer_sim::reach::hands(centre, up)).length();
        if far > creeer_sim::reach::REACH {
            return Err(format!("{far:.2} m from the hands: you walked away"));
        }
        Ok(())
    }
}
