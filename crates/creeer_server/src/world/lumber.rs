//! Server-authoritative primary lumber breakdown & powered sawmill execution (G3.1 Phase 4).
//!
//! All speeds, yields, species cleavage factors, and board geometry come from
//! `data/woodworking.ron` (`creeer_sim::woodworking::Woodworking`). Players start with zero
//! metal: a knapped stone flake or bound stone axe can rive planks, hew square beams, shave
//! round shafts, and split cog-slabs from debarked logs; metal hand tools work faster with less
//! waste; a spinning mechanical circular saw (`MechKind::Saw`) mills fed timber automatically.

use super::item_bodies::body_of;
use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::message::{LumberOp, Target};
use creeer_sim::items::{Form, Item};
use creeer_sim::strike;
use creeer_sim::tools::Kind as ToolKind;
use creeer_sim::woodworking::{Operation, Stock, ToolTier, Woodworking};
use std::collections::BTreeMap;

#[path = "lumber_stock.rs"]
mod stock;
use stock::{StockInfo, describe_piece, net_to_op, op_verb, piece_stock};

/// Effective work per pass for a handheld knapped stone flake/wedge without a haft (J).
const FLAKE_PASS_ENERGY: f64 = 95.0;

/// Server-owned woodworking configuration and per-entity work progress.
#[derive(Debug)]
pub(super) struct LumberState {
    pub(super) cfg: Woodworking,
    /// Accumulated effective work (J) on each entity for its current operation.
    pub(super) progress: BTreeMap<EntityId, (Operation, f64)>,
}

impl LumberState {
    pub(super) fn from_data(data: &Data) -> Self {
        let cfg = Woodworking::from_data(data).expect("the packs' woodworking.ron loads");
        Self {
            cfg,
            progress: BTreeMap::new(),
        }
    }
}

impl ServerWorld {
    /// Avatar `by` performs one pass of primary lumber breakdown (`op`) on `target`.
    pub(super) fn work_lumber(
        &mut self,
        by: EntityId,
        target: &Target,
        op: LumberOp,
    ) -> Result<(), String> {
        if self.people.get(&by).is_some_and(people::Person::fallen) {
            return Err("down".into());
        }
        let reached = self.reached(by, target.body, target.at, target.seen)?;
        let (idx, _) = reached.body.ok_or("aim at a debarked log or timber")?;
        let id = self.ids[idx];
        if self.world.bodies[idx].structure.is_anchored() {
            return Err("cannot break down a fastened or anchored timber".into());
        }
        let (tier, pass_energy, peak_force) = self.woodworking_tool(by)?;
        let info = self.timber_stock(id, true)?;
        let sim_op = net_to_op(op);
        let need = self.lumber.cfg.work_required(&info.stock, sim_op, tier)?;

        let entry = self.lumber.progress.entry(id).or_insert((sim_op, 0.0));
        if entry.0 != sim_op {
            *entry = (sim_op, 0.0);
        }
        entry.1 += pass_energy;
        let done = entry.1;
        if peak_force > 0.0 {
            self.binding_bears(by, peak_force);
        }
        if done < need {
            let pct = ((done / need) * 100.0).clamp(1.0, 99.0);
            let tier_name = self.lumber.cfg.tier(tier).label.clone();
            self.note(by, format!("{}: {pct:.0}% ({tier_name})", op_verb(sim_op)));
            return Ok(());
        }
        self.lumber.progress.remove(&id);
        let note = self.finish_breakdown(id, &info, sim_op, tier)?;
        self.note(by, note);
        Ok(())
    }

    /// Whether `id` is a loose log or wood timber that a spinning circular saw can mill.
    pub(super) fn is_sawable_timber(&self, id: EntityId) -> bool {
        self.timber_stock(id, false).is_ok_and(|info| {
            self.lumber
                .cfg
                .work_required(&info.stock, Operation::Rive, ToolTier::PoweredSaw)
                .is_ok()
        })
    }

    /// Saw cut depth (m) needed for a spinning `MechKind::Saw` to finish milling entity `id`.
    pub(super) fn sawmill_cut_depth(&self, id: EntityId) -> Option<f64> {
        Some(self.timber_stock(id, false).ok()?.stock.cut_depth())
    }

    /// Advances accumulated saw cut depth from this tick's spinning sawblade hits and splits
    /// any log/timber whose cut reached through its full thickness.
    pub(super) fn advance_saw_cuts(&mut self, hits: &[creeer_sim::mech_world::SawHit]) {
        let mut done = Vec::new();
        for hit in hits {
            let id = EntityId(hit.entity);
            let total = {
                let entry = self.mech.saw_cuts.entry(id).or_default();
                *entry += hit.cut_depth;
                *entry
            };
            if self.sawmill_cut_depth(id).is_some_and(|d| total >= d) {
                done.push(id);
            }
        }
        for id in done {
            self.complete_sawmill_cut(id);
        }
    }

    /// Finishes sawing entity `id` on a powered circular sawbench into clean sawn planks + sawdust.
    pub(super) fn complete_sawmill_cut(&mut self, id: EntityId) {
        self.mech.saw_cuts.remove(&id);
        self.lumber.progress.remove(&id);
        let Ok(info) = self.timber_stock(id, false) else {
            return;
        };
        let holders: Vec<EntityId> = self
            .carrying
            .iter()
            .filter(|(_, c)| c.load == id)
            .map(|(&av, _)| av)
            .collect();
        for av in holders {
            self.let_go(av);
        }
        let Ok(note) = self.finish_breakdown(id, &info, Operation::Rive, ToolTier::PoweredSaw)
        else {
            return;
        };
        for av in self.avatars() {
            if let Some(i) = self.index(av)
                && (self.world.bodies[i].structure.position[0] - info.pos).length() < 8.0
            {
                self.note(av, format!("sawmill: {note}"));
            }
        }
    }

    /// Classifies avatar `by`'s active tool into `(ToolTier, pass_energy_j, binding_force_n)`.
    fn woodworking_tool(&self, by: EntityId) -> Result<(ToolTier, f64, f64), String> {
        let i = self.index(by).ok_or("no such avatar")?;
        let player = self.players[i]
            .as_deref()
            .ok_or("only a player works wood")?;
        if let Some(&tool_idx) = self.wields.get(player) {
            let tool = self
                .tools
                .get(usize::from(tool_idx))
                .ok_or("unknown tool")?;
            let swing = strike::swing(tool);
            return match tool.kind {
                ToolKind::Saw => Ok((ToolTier::MetalSaw, swing.energy.max(120.0), 0.0)),
                ToolKind::Axe => Ok((ToolTier::MetalAxe, swing.energy, 0.0)),
                _ => Err("hold a stone flake, stone axe, metal axe, or saw to work timber".into()),
            };
        }
        let held = self
            .carried(by)
            .and_then(|c| self.items.bodies.get(&c))
            .ok_or("hold a knapped stone flake, bound stone axe, metal axe, or saw")?;
        match held {
            Item::Made(_) if held.head().is_some_and(|h| h.edge.is_some()) => {
                let head_mat = held.head().map_or("", |h| h.material.as_str());
                let sw = held
                    .swinging()
                    .map(|s| strike::swing_of(s.mass, s.gyration, s.carry, s.strike));
                let energy = sw.map_or(110.0, |s| s.energy.max(95.0));
                let force = sw.map_or(0.0, |s| s.mass * s.speed / super::making::CONTACT);
                let is_stone = self
                    .items
                    .densities
                    .as_ref()
                    .is_none_or(|d| d.breaks(head_mat).is_some());
                Ok((
                    if is_stone {
                        ToolTier::Stone
                    } else {
                        ToolTier::MetalAxe
                    },
                    energy,
                    force,
                ))
            }
            Item::Piece(piece, _) if piece.edge.is_some() => {
                Ok((ToolTier::Stone, FLAKE_PASS_ENERGY, 0.0))
            }
            _ => Err("hold a knapped stone flake, bound stone axe, metal axe, or saw".into()),
        }
    }

    /// Extracts physical `Stock`, world centre, aligned frame `(along, up, side)`, and whether
    /// `id` is a felled `TreePart`. When `require_debarked` is true, un-debarked felled logs are
    /// rejected with a clear hint to press `X` first.
    fn timber_stock(&self, id: EntityId, require_debarked: bool) -> Result<StockInfo, String> {
        let idx = self.index(id).ok_or("timber is gone")?;
        let s = &self.world.bodies[idx].structure;
        let (pos, turn) = (s.position[0], s.orientation[0]);
        let plumb = character::plumb(&self.world, pos);

        let (along, stock, is_tree) = if let Some(part) = self.trees.parts.get(&id) {
            let forest = self.trees.forest.as_ref().ok_or("no forest")?;
            let tree = forest.grow_part(part).ok_or("tree missing")?;
            if !tree.kept(part).is_empty() {
                return Err("limb the branches off this log first".into());
            }
            let debarked = self.trees.debarked.get(&id).copied().unwrap_or(0);
            if require_debarked && debarked < 100 {
                return Err(format!(
                    "debark the log first ({debarked}% stripped — press X)"
                ));
            }
            let length = (part.to - part.from).max(0.05);
            let (mass, _, _) = tree.part_mass(part);
            let density = tree.density;
            let radius = (mass / (density * std::f64::consts::PI * length)).sqrt();
            let material = forest.species[usize::from(part.species)].wood.clone();
            let st = Stock::Log {
                length,
                radius,
                mass,
                material,
                density,
            };
            ((turn * DVec3::Z).normalize_or(DVec3::X), st, true)
        } else {
            let Some(Item::Piece(piece, inside)) = self.items.bodies.get(&id) else {
                return Err("aim at a debarked log or wooden timber".into());
            };
            if !inside.is_empty() || piece.wall > 0.0 {
                return Err("cannot break down a container".into());
            }
            if !self
                .items
                .densities
                .as_ref()
                .is_some_and(|d| d.is_wood(&piece.material))
            {
                return Err("that is not wood".into());
            }
            let (st, along) = piece_stock(piece, turn)?;
            (along, st, false)
        };
        let up = plumb
            .reject_from(along)
            .normalize_or(along.any_orthonormal_vector());
        Ok(StockInfo {
            stock,
            pos,
            along,
            up,
            side: along.cross(up).normalize(),
            is_tree,
        })
    }

    /// Replaces source entity `id` with its broken-down lumber pieces and conserved wood chips.
    fn finish_breakdown(
        &mut self,
        id: EntityId,
        info: &StockInfo,
        op: Operation,
        tier: ToolTier,
    ) -> Result<String, String> {
        let out = self.lumber.cfg.breakdown(&info.stock, op, tier)?;
        if info.is_tree {
            self.remove_entity(id);
        } else {
            self.remove_item(id);
        }
        let out_turn =
            DQuat::from_mat3(&DMat3::from_cols(info.along, info.up, info.side)).normalize();
        let count = out.pieces.len();
        #[allow(clippy::cast_precision_loss)]
        let half_n = 0.5 * (count.saturating_sub(1)) as f64;
        let first_desc = out
            .pieces
            .first()
            .map(|p| describe_piece(p, op))
            .unwrap_or_default();

        for (k, piece) in out.pieces.into_iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let kf = k as f64;
            let spot = match (op, piece.form) {
                (Operation::Slab, Form::Block { size }) if count > 1 => {
                    info.pos
                        + info.along * ((kf - half_n) * (size.x + 0.04))
                        + info.up * (0.5 * size.y)
                }
                (_, Form::Block { size }) => info.pos + info.up * (kf * (size.y + 0.008) + 0.02),
                (_, Form::Rod { .. }) => info.pos + info.up * 0.02,
                _ => info.pos,
            };
            let item = Item::Piece(piece, Vec::new());
            let mut body = body_of(&item, spot);
            body.structure.position[0] = spot;
            body.structure.orientation[0] = out_turn;
            body.structure.velocity[0] = DVec3::ZERO;
            body.structure.angular_velocity[0] = DVec3::ZERO;
            body.solver.reset_history(&body.structure);
            let new_id = self.add_unlifted(body);
            self.items.bodies.insert(new_id, item);
            self.clear_placed_overlap(new_id);
        }

        let chip_note = if let Some(chips) = out.chips {
            let kg = chips.mass;
            let label = match tier {
                ToolTier::MetalSaw | ToolTier::PoweredSaw => "sawdust",
                ToolTier::Stone | ToolTier::MetalAxe => "chips",
            };
            self.lay(
                Item::Bulk(chips),
                info.pos + info.side * 0.38 + info.up * 0.08,
                DQuat::from_rotation_arc(DVec3::Z, info.up),
            );
            format!(" + {kg:.1} kg {label}")
        } else {
            String::new()
        };
        self.world.wake_near(info.pos, 1.8);
        Ok(format!("{count}x {first_desc}{chip_note}"))
    }
}
