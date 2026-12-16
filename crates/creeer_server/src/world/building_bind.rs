//! Binding a head to a haft by contact (GS-14, ADR-0071 D2g): where a player
//! fastens with a lashing aimed at a head while a haft is in the hands, the
//! timed joining queue winds bast from the pockets about the contact (point,
//! haft direction, bast mass) and ends in the existing bind-split assembly.
//! Gates are geometry only: no fastening contact stands at the aimed head
//! (parts touching there fasten to structures instead), the haft's and
//! head's actual extents give the wrap about the joint, and the pockets hold
//! bast by mass. No form kinds are consulted.

use super::building::{BindContact, BindHead, UnderWay, Work};
use super::*;
use creeer_building::fasteners::Kind;
use creeer_sim::items::{Form, Item, Piece};
use creeer_sim::making;

impl ServerWorld {
    /// Begins binding `head` to the haft in `by`'s hands at the contact point
    /// `at`, wound with bast from the pockets, when the fastening contact is
    /// that binding: a lashing named (or none named), a haft held, and no
    /// fastening contact standing at the aimed head (a body head touching
    /// another part there fastens to structures instead). `None`: not a
    /// binding contact, the generic fastening stands. `Some(Err)`: a binding
    /// contact refused, naming the geometry or law fact that refuses it.
    pub(in crate::world) fn try_bind_contact(
        &mut self,
        by: EntityId,
        head: BindHead,
        at: DVec3,
        fastener_name: &str,
    ) -> Option<Result<(), String>> {
        let (k, _explicit) = if fastener_name.is_empty() {
            (
                self.building
                    .fasteners
                    .iter()
                    .position(|f| matches!(f.kind, Kind::Lashing { .. }))?,
                false,
            )
        } else {
            let k = self
                .building
                .fasteners
                .iter()
                .position(|f| f.name == fastener_name)?;
            if !matches!(self.building.fasteners[k].kind, Kind::Lashing { .. }) {
                return None;
            }
            (k, true)
        };
        let haft_id = self.carried(by)?;
        if matches!(head, BindHead::Body(id) if id == haft_id) {
            return None;
        }
        let haft = self.entity_piece(haft_id)?;
        let head_piece = self.bind_head_piece(by, head)?;
        if let BindHead::Body(id) = head
            && self.touching_at(id, at).is_ok()
        {
            // Parts touch there: the generic queue fastens them (a nail or a
            // lashing into a structure). A binding contact stands only where
            // no fastening contact does — the aimed head touches nothing to
            // fasten to, so winding it onto the haft is the contact there.
            return None;
        }
        let wrap = making::wrap_around(&haft, &head_piece);
        let (material, bast_kg) = match self.bast_plan(by, 2.0 * wrap) {
            Ok(plan) => plan,
            Err(why) => return Some(Err(why)),
        };
        // The contact direction: the haft's long axis under its pose now.
        let direction = self
            .index(haft_id)
            .map(|i| {
                (self.world.bodies[i].structure.orientation[0] * long_axis(&haft))
                    .normalize_or(DVec3::X)
            })
            .unwrap_or(DVec3::X);
        let seconds = self.building.fasteners[k].seconds.unwrap_or(2.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let done = self.tick + (seconds * super::TICKS).ceil() as u64;
        let part = match head {
            BindHead::Body(id) => id,
            BindHead::Lying(_) => haft_id,
        };
        self.building.under_way.insert(
            by,
            UnderWay {
                part,
                at,
                fastener: k,
                done,
                work: Work::Bind,
            },
        );
        self.building.binds.insert(
            by,
            BindContact {
                haft: haft_id,
                head,
                direction,
                bast_material: material,
                bast_kg,
            },
        );
        self.building.hammer.insert(by, (self.tick, 0));
        self.note(
            by,
            format!(
                "fastening ({}): {seconds:.1} s",
                self.building.fasteners[k].name
            ),
        );
        Some(Ok(()))
    }

    /// A binding under way, its time up: the haft still in the hands, the head
    /// still there, and the bast mass still in the pockets are wound about the
    /// joint into the bind-split assembly, told as what was made and what it
    /// holds. Returns the note on success.
    pub(super) fn bind_due(&mut self, by: EntityId, u: &UnderWay) -> Result<String, String> {
        let contact = self
            .building
            .binds
            .remove(&by)
            .ok_or("the binding was never begun")?;
        self.within_reach(by, u.at)?;
        if self.carried(by) != Some(contact.haft) {
            return Err("the haft is no longer in your hands".into());
        }
        let haft = self.entity_piece(contact.haft).ok_or("the haft is gone")?;
        let head_piece = self
            .bind_head_piece(by, contact.head)
            .ok_or("the head is gone")?;
        let strength = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.strength(&contact.bast_material))
            .ok_or_else(|| format!("{} has no strength in the packs", contact.bast_material))?;
        let across = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.across(&haft.material));
        // The lashing's friction pair, from the packs: no pair, no binding —
        // named, never a silent default.
        let friction = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.friction(&contact.bast_material, &haft.material))
            .ok_or_else(|| {
                format!(
                    "no friction pair for {} on {}",
                    contact.bast_material, haft.material
                )
            })?;
        // The bast by mass: whole pocket pieces of the contact's material
        // until the reserved mass is met, wound as one strip of their mass.
        let mut taken: Vec<(usize, usize, Piece)> = Vec::new();
        let mut mass = 0.0;
        for (p, k, piece) in self.pocket_bast(by) {
            if piece.material == contact.bast_material {
                mass += piece.mass();
                taken.push((p, k, piece));
                if mass >= contact.bast_kg {
                    break;
                }
            }
        }
        if mass < contact.bast_kg {
            return Err(format!(
                "the {:.3} kg of {} bast for the winding is gone from your pockets",
                contact.bast_kg, contact.bast_material
            ));
        }
        let longest = taken
            .iter()
            .max_by(|a, b| a.2.form.extents()[0].total_cmp(&b.2.form.extents()[0]))
            .expect("the reserved bast is taken")
            .2
            .clone();
        let [_, wid, thick] = longest.form.extents();
        let rho = longest.density;
        let section = rho * wid * thick;
        if !(section > 0.0 && section.is_finite()) {
            return Err(format!(
                "the {} bast in your pockets is {} m across: nothing to wind with",
                contact.bast_material, wid
            ));
        }
        let binding = Piece::solid(
            &contact.bast_material,
            rho,
            Form::Block {
                size: DVec3::new(mass / section, wid, thick),
            },
        );
        let made = making::bind_split(haft, head_piece, binding, strength, across, friction)?;
        // The bast goes into the winding, whole pieces out of the pockets.
        let mut remove: Vec<(usize, usize)> = taken.iter().map(|(p, k, _)| (*p, *k)).collect();
        remove.sort_unstable_by(|a, b| b.cmp(a));
        self.change_pockets(by, |pockets| {
            for (p, k) in remove {
                pockets[p].take(k);
            }
        });
        match contact.head {
            BindHead::Body(id) => {
                if self.items.bodies.contains_key(&id) {
                    self.remove_item(id);
                } else {
                    self.solids.bodies.remove(&id);
                    self.remove_entity(id);
                }
            }
            BindHead::Lying(id) => self.take_lying(id),
        }
        let note = format!(
            "bound: {}; it holds {:.0} N",
            creeer_sim::items::kit::describe(&Item::Made(Box::new(made.clone()))),
            made.hold
        );
        self.swap_held(by, Item::Made(Box::new(made)))?;
        Ok(note)
    }

    /// Whether body `id` is a haft or head of a binding under way: such a
    /// body stays a body until the winding ends (a small head at rest would
    /// otherwise be laid as loose scenery mid-queue, GS-14).
    pub(in crate::world) fn bind_involves(&self, id: EntityId) -> bool {
        self.building
            .binds
            .values()
            .any(|c| c.haft == id || matches!(c.head, BindHead::Body(h) if h == id))
    }

    /// The piece a binding contact's head is: a body's piece, or the loose
    /// thing lying at its id as a piece.
    fn bind_head_piece(&self, by: EntityId, head: BindHead) -> Option<Piece> {
        match head {
            BindHead::Body(id) => self.entity_piece(id),
            BindHead::Lying(id) => match self.lying_in_reach(by, id).ok()? {
                (Item::Piece(p, _), ..) => Some(p),
                _ => None,
            },
        }
    }

    /// The bast the pockets wind `needed` m with: the first bast material (in
    /// pocket order) whose pieces wind that length, with the mass that length
    /// is at their section. Refused naming the metres the pockets do give.
    fn bast_plan(&self, by: EntityId, needed: f64) -> Result<(String, f64), String> {
        let mut by_material: Vec<(String, Vec<Piece>)> = Vec::new();
        for (_, _, piece) in self.pocket_bast(by) {
            match by_material.iter_mut().find(|(m, _)| *m == piece.material) {
                Some((_, pieces)) => pieces.push(piece),
                None => by_material.push((piece.material.clone(), vec![piece])),
            }
        }
        let mut best: Option<(f64, String)> = None;
        for (material, pieces) in &by_material {
            let longest = pieces
                .iter()
                .max_by(|a, b| a.form.extents()[0].total_cmp(&b.form.extents()[0]))
                .expect("a material with pieces");
            let [_, wid, thick] = longest.form.extents();
            let section = longest.density * wid * thick;
            if !(section > 0.0 && section.is_finite()) {
                continue;
            }
            let mass: f64 = pieces.iter().map(Piece::mass).sum();
            let len = mass / section;
            if len >= needed {
                return Ok((material.clone(), needed * section));
            }
            if best.as_ref().is_none_or(|(l, _)| len > *l) {
                best = Some((len, material.clone()));
            }
        }
        match best {
            None => Err(
                "no bast in your pockets to wind about the head: peel bark and pick it up".into(),
            ),
            Some((len, material)) => Err(format!(
                "the bast in your pockets winds {len:.2} m of {material}: two turns \
                 ({needed:.2} m) about the joint would hold"
            )),
        }
    }
}

/// A piece's long axis in its own frame (unit): a rod's, its form's +x; a
/// block's or lump's, its longest size axis; a ball's, +x.
fn long_axis(piece: &Piece) -> DVec3 {
    match piece.form {
        Form::Rod { .. } | Form::Ball { .. } => DVec3::X,
        Form::Block { size } | Form::Lump { size } => {
            if size.x >= size.y && size.x >= size.z {
                DVec3::X
            } else if size.y >= size.z {
                DVec3::Y
            } else {
                DVec3::Z
            }
        }
    }
}
