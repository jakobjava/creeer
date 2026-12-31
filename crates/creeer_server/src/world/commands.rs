//! What players ask of the world: crates, balls, frames, machines and kit items put down, items
//! put away and taken out (G1.6a, `items.rs`), terrain dug and
//! filled, the world cleared, each checked against the limits (`world.rs`).

use super::*;
use creeer_sim::items::Item;

impl ServerWorld {
    /// Does what a player asks, `by` their avatar (none: the host itself, unchecked).
    ///
    /// # Errors
    /// What was refused, and why.
    pub fn apply(&mut self, command: &Command, by: Option<EntityId>) -> Result<(), String> {
        let _scope = profile::scope("command");
        // The sandbox's commands, within 500 m: a creative or test server's alone (G1.4d).
        let sandbox = !matches!(
            command,
            Command::Look { .. }
                | Command::HandTool { .. }
                | Command::Strike { .. }
                | Command::Grab(_)
                | Command::Drop
                | Command::Throw(_)
                | Command::Stow(_)
                | Command::TakeOut { .. }
                | Command::PutIn(_)
                | Command::TakeFrom { .. }
                | Command::Open(_)
                | Command::Pick { .. }
                | Command::StrikeLoose { .. }
                | Command::StrikeTree { .. }
                | Command::Fasten { .. }
                | Command::Unfasten(_)
                | Command::SetPost(_)
                | Command::Mech(_)
                | Command::WantSolid(_)
                | Command::Stance { .. }
                | Command::DragAim { .. }
                | Command::Stroke(_)
                | Command::Knock(_)
                | Command::Sleep { .. }
                | Command::Pour { .. }
        );
        if sandbox && by.is_some() && !self.creative {
            return Err("only on a creative server".into());
        }
        let near = by
            .and_then(|id| self.index(id))
            .map(|i| self.world.bodies[i].structure.position[0]);
        let within = |p: DVec3| -> Result<(), String> {
            if !p.is_finite() {
                return Err("a point that is not finite".into());
            }
            match near {
                Some(a) if (p - a).length() > REACH => Err(format!("beyond reach ({REACH} m)")),
                _ => Ok(()),
            }
        };
        match command {
            Command::Look { skin, hair } => {
                let player = (by.and_then(|id| self.index(id)))
                    .and_then(|i| self.players[i].clone())
                    .ok_or("only a player has a look")?;
                self.set_look(&player, *skin, *hair);
            }
            Command::Strike { target, started } => {
                self.strike(by.ok_or("only a player strikes")?, target, *started)?;
            }
            Command::Grab(target) => self.grab(by.ok_or("only a player grabs")?, target)?,
            Command::Stance { target, on } => {
                self.stance(by.ok_or("only a player works at a bench")?, target, *on)?
            }
            Command::DragAim { target, held } => {
                self.drag_aim(by.ok_or("only a player drags")?, target, *held)?
            }
            Command::Stroke(stroke) => {
                self.stroke(by.ok_or("only a player works")?, stroke)?;
            }
            Command::Knock(knock) => {
                self.knock(by.ok_or("only a player works")?, knock)?;
            }
            Command::PrintPattern(print) => {
                within(print.at)?;
                self.print_pattern(by.ok_or("only a player prints")?, print)?;
            }
            Command::Sleep { seconds } => {
                self.request_sleep(by, *seconds)?;
            }
            Command::Pour { target } => {
                self.pour(by.ok_or("only a player pours")?, *target)?;
            }
            Command::Mech(cmd) => self.apply_mech(cmd, by)?,
            Command::Drop => self.lets_go(by.ok_or("only a player lets go")?)?,
            Command::Throw(direction) => {
                self.throw(by.ok_or("only a player throws")?, *direction)?
            }
            Command::Stow(target) => self.stow(by.ok_or("only a player")?, target.as_ref())?,
            Command::TakeOut { pocket, item } => {
                self.take_out(by.ok_or("only a player")?, *pocket, *item)?;
            }
            Command::PutIn(target) => self.put_in(by.ok_or("only a player")?, target)?,
            Command::TakeFrom { container, item } => {
                self.take_from(by.ok_or("only a player")?, container, *item)?;
            }
            Command::Open(target) => self.open(by.ok_or("only a player")?, target)?,
            Command::Pick { loose, pocket } => {
                self.pick(by.ok_or("only a player")?, *loose, *pocket)?
            }
            Command::WantSolid(id) => {
                // Rule-e resync: tell this solid whole again (the send
                // round forgets and re-spawns it for everyone). A compound
                // piece is told through its root entity's kind.
                self.changed.push(self.compound_root_of(*id));
            }
            Command::Fasten { target, fastener } => {
                let by = by.ok_or("only a player")?;
                let part = if let Some(part) = target.body {
                    // In the hands, it is where the hands hold it; the point is where the
                    // crosshair rests it against something (G2.11).
                    if self.carried(by) == Some(part) {
                        within(target.at)?;
                    } else {
                        self.reached(by, Some(part), target.at, target.seen)?;
                    }
                    part
                } else {
                    // A standing tree's trunk aimed at (G2.9): the part touching it there.
                    within(target.at)?;
                    self.within_reach(by, target.at)?;
                    match self.part_at_trunk(target.at) {
                        Ok(part) => part,
                        Err(why) => {
                            // A loose head lying at the point (GS-14): the
                            // binding contact, or the trunk refusal stands.
                            let lying = self
                                .items
                                .laid
                                .iter()
                                .filter(|(_, (item, centre, _))| {
                                    matches!(item, Item::Piece(..))
                                        && (*centre - target.at).length() < super::building::NEAR
                                })
                                .min_by(|a, b| {
                                    (a.1.1 - target.at)
                                        .length()
                                        .total_cmp(&(b.1.1 - target.at).length())
                                })
                                .map(|(id, _)| *id);
                            match lying.and_then(|id| {
                                self.try_bind_contact(
                                    by,
                                    super::building::BindHead::Lying(id),
                                    target.at,
                                    fastener,
                                )
                            }) {
                                Some(begun) => begun?,
                                None => return Err(why),
                            }
                            return Ok(());
                        }
                    }
                };
                self.begin_fastening(by, part, target.at, fastener)?;
            }
            Command::SetPost(target) => {
                let by = by.ok_or("only a player")?;
                self.reached(by, target.body, target.at, target.seen)?;
                let part = target.body.ok_or("nothing there to set")?;
                self.begin_post(by, part, target.at)?;
            }
            Command::Unfasten(target) => {
                let by = by.ok_or("only a player")?;
                let built = if let Some(built) = target.body {
                    self.reached(by, Some(built), target.at, target.seen)?;
                    built
                } else {
                    // A standing tree's trunk aimed at (G2.9): what is fastened to it there.
                    within(target.at)?;
                    self.within_reach(by, target.at)?;
                    self.joint_to_tree_near(target.at)?
                };
                self.begin_unfastening(by, built, target.at)?;
            }
            Command::StrikeLoose { loose, started } => {
                self.strike_loose(by.ok_or("only a player")?, *loose, *started)?;
            }
            Command::StrikeTree {
                tree,
                target,
                look,
                started,
            } => {
                self.strike_tree(by.ok_or("only a player")?, *tree, target, *look, *started)?;
            }
            Command::Kit { item, at } => {
                within(*at)?;
                self.materialise_trees_about(*at, 0.5);
                self.drop_kit(*item, *at)?;
            }
            Command::HandTool { tool } => {
                self.hand_tool(by.ok_or("only a player holds a tool")?, *tool)?;
            }
            Command::Crate(at) => {
                within(*at)?;
                self.materialise_trees_about(*at, 0.71);
                let mut body = Body::rigid(
                    Shape::Box {
                        half: DVec3::splat(0.5),
                    },
                    200.0,
                    *at,
                    DT,
                );
                body.structure.orientation[0] = upright(*at);
                // A debug timber crate (its mass is the command's, its surface the pack's).
                self.tag_surface(&mut body, "spruce_c24");
                self.add(body, None);
            }
            Command::Box(at) => {
                within(*at)?;
                self.materialise_trees_about(*at, 0.29);
                // As the play scene's: 0.4 m of wood, 15 kg (G1.4f: one to carry).
                let half = DVec3::splat(0.2);
                let mut body = Body::rigid(Shape::Box { half }, 15.0, *at, DT);
                body.structure.orientation[0] = upright(*at);
                self.tag_surface(&mut body, "spruce_c24");
                self.add(body, None);
            }
            Command::Ball(at) => {
                within(*at)?;
                self.materialise_trees_about(*at, 0.4);
                let mut body = Body::rigid(Shape::Sphere { radius: 0.4 }, 300.0, *at, DT);
                self.tag_surface(&mut body, "granite");
                self.add(body, None);
            }
            Command::Frame(at) => {
                within(*at)?;
                self.materialise_trees_about(*at, 1.5);
                self.add(frame(*at, self.items.densities.as_ref()), None);
            }
            Command::Powerhouse(at) => {
                within(*at)?;
                self.place_powerhouse(*at);
            }
            Command::Edit(bytes) => {
                let edits = Edits::from_bytes(bytes).map_err(|e| e.to_string())?;
                let [edit] = edits.log() else {
                    return Err("an edit command holds one edit".into());
                };
                let (lo, hi) = edit.brush().bounds();
                within((lo + hi) * 0.5)?;
                let rocks = self.terrain.planet().geology.rocks.rocks.len();
                check(edit, rocks)?;
                self.terrain.edit(*edit);
                // Bodies resting on removed ground must fall.
                self.world
                    .wake_near((lo + hi) * 0.5, (hi - lo).length() * 0.5 + 1.0);
            }
            Command::Clear => {
                self.stand_all();
                self.flush();
                while let Some(key) = self.parked.find(|_| true) {
                    self.unpark(key);
                }
                let players = &self.players;
                let map = self.world.retain_bodies(|i, _| players[i].is_some());
                self.surroundings.retain(&map);
                (self.ids, self.players) = (kept(&map, &self.ids), kept(&map, &self.players));
                self.reindex();
            }
        }
        Ok(())
    }
}

/// Whether an edit is one a tool makes, filling a rock this planet has (`rocks` of them):
/// an unknown rock id would crash every later blow dug into the fill.
fn check(edit: &Edit, rocks: usize) -> Result<(), String> {
    if let Edit::Fill(_, rock) = edit
        && usize::from(*rock) >= rocks
    {
        return Err("a fill of a rock this planet does not have".into());
    }
    match *edit.brush() {
        Brush::Sphere { center, radius }
            if center.is_finite() && radius > 0.0 && radius <= MOST_BRUSH =>
        {
            Ok(())
        }
        Brush::Capsule { a, b, radius }
            if a.is_finite()
                && b.is_finite()
                && radius > 0.0
                && radius <= MOST_BRUSH
                && (b - a).length() <= MOST_TUNNEL =>
        {
            Ok(())
        }
        _ => Err(format!(
            "a brush larger than a tool's ({MOST_BRUSH} m, tunnels {MOST_TUNNEL} m)"
        )),
    }
}

/// The items of `v` whose bodies `map` kept.
pub(super) fn kept<T: Clone>(map: &[Option<usize>], v: &[T]) -> Vec<T> {
    map.iter()
        .zip(v)
        .filter(|(m, _)| m.is_some())
        .map(|(_, x)| x.clone())
        .collect()
}
