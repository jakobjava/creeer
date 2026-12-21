//! Built structures falling apart in the world (G2.5, ADR-0033): after each step, a structure
//! whose broken joints or members leave pieces (`World::fall_apart`) is one entity per piece.
//! The first keeps its entity; the others are new, each with its share of the structure's
//! record (its elements' woods; the items it was made of stay with the first, for G2.6).
//! Hands holding a node of the structure as it was follow that node to its piece (and let go
//! if the node was dropped with its piece): the pieces renumber their nodes, so a stale
//! `(load, node)` would grip another node, or none where it stands. What clients were told
//! of the grip (`Carry::told`) is retaken for the piece, in its node 0's frame.

use super::building::Built;
use super::building_cut::Link;
use super::building_cut_gap::{part_chain_all, split_parts_for_pieces};
use super::*;
use std::collections::BTreeMap;

impl ServerWorld {
    /// Gives each piece of the structures that came apart in the last step its entity.
    pub(super) fn come_apart(&mut self) {
        // Snapshot pre-break station chains (including broken elements) only for
        // bodies about to fall apart from broken members: zero allocations on
        // ordinary ticks.
        let mut pre_chains: BTreeMap<usize, Vec<Vec<Link>>> = BTreeMap::new();
        for (i, body) in self.world.bodies.iter().enumerate() {
            if body.structure.element_count() == 0 || body.structure.elements_broken() == 0 {
                continue;
            }
            let Some(id) = self.ids.get(i) else {
                continue;
            };
            let Some(parts) = self.building.part_solids.get(id) else {
                continue;
            };
            let chains = parts
                .iter()
                .map(|part| part_chain_all(&body.structure, &part.elements))
                .collect();
            pre_chains.insert(i, chains);
        }
        for (i, pieces, moved) in self.world.fall_apart() {
            let Some(&first) = self.ids.get(i) else {
                continue;
            };
            self.surroundings.forget(i);
            let record = self.building.built.remove(&first);
            let solids = self.building.part_solids.remove(&first);
            let split_solids = solids.as_deref().map(|parts| {
                split_parts_for_pieces(parts, pre_chains.get(&i).map(Vec::as_slice), &pieces)
            });
            let mut entity_of: Vec<(usize, EntityId)> = Vec::with_capacity(pieces.len());
            for (k, (at, kept)) in pieces.into_iter().enumerate() {
                let id = if k == 0 {
                    first
                } else {
                    let id = EntityId(self.next_id);
                    self.next_id += 1;
                    self.index.insert(id, self.ids.len());
                    self.ids.push(id);
                    self.players.push(None);
                    debug_assert_eq!(self.ids.len() - 1, at, "pieces come at the world's end");
                    id
                };
                entity_of.push((at, id));
                if let Some(r) = &record {
                    let woods = kept
                        .iter()
                        .map(|&e| r.woods.get(e).cloned().flatten())
                        .collect();
                    let items = if k == 0 { r.items.clone() } else { Vec::new() };
                    self.building.built.insert(id, Built { items, woods });
                }
                if let Some(mine) = split_solids.as_ref().and_then(|all| all.get(k))
                    && !mine.is_empty()
                {
                    self.building.part_solids.insert(id, mine.clone());
                }
            }
            // The hands on the structure as it was: onto the held node's piece and place
            // there, or let go where the held node was dropped with its piece.
            let carriers: Vec<EntityId> = self.carrying.keys().copied().collect();
            for by in carriers {
                let Some(node) = self
                    .carrying
                    .get(&by)
                    .filter(|c| c.load == first)
                    .map(|c| c.node)
                else {
                    continue;
                };
                match moved.iter().find(|m| m.0 == node) {
                    Some(&(_, at, node)) => {
                        let Some(&id) = entity_of.iter().find(|(b, _)| *b == at).map(|x| &x.1)
                        else {
                            self.let_go(by);
                            continue;
                        };
                        {
                            let c = self.carrying.get_mut(&by).expect("a carrier");
                            c.load = id;
                            c.node = node;
                        }
                        // What clients were told names the load in its node 0's frame:
                        // retaken for the piece, as when the grip was first taken (else
                        // `tell_grips`' due-check, which never compares the load, leaves
                        // them drawing the hands on the frame as it was).
                        self.grip_taken(by);
                        self.changed.extend([by, id]);
                        self.items.changed.insert(by);
                    }
                    None => self.let_go(by),
                }
            }
        }
    }

    /// Elements a physics step appended take their first half's wood: a member split by
    /// buckling appends its second half as the last element (`split_member`), past the end
    /// of `woods` as the step found it. Its first half is the element ending at its first
    /// node, of its parent's wood, so the appended half keeps it (and stays sawn and
    /// fastenable, as the parent was).
    pub(super) fn sync_woods(&mut self) {
        // The common tick allocates nothing: bodies whose woods are already in sync (the
        // usual case, every tick) are passed over by length alone; only a body a split
        // left behind collects its members below.
        let mut behind: Vec<EntityId> = Vec::new();
        for (id, record) in &self.building.built {
            if let Some(i) = self.index(*id)
                && record.woods.len() < self.world.bodies[i].structure.element_count()
            {
                behind.push(*id);
            }
        }
        for id in behind {
            let Some(i) = self.index(id) else {
                continue;
            };
            let members: Vec<Option<(usize, usize)>> =
                (0..self.world.bodies[i].structure.element_count())
                    .map(|e| {
                        self.world.bodies[i]
                            .structure
                            .member(e)
                            .map(|(a, b, _)| (a, b))
                    })
                    .collect();
            let Some(record) = self.building.built.get_mut(&id) else {
                continue;
            };
            while record.woods.len() < members.len() {
                let e = record.woods.len();
                let parent = members[e]
                    .and_then(|(a, _)| members.iter().position(|m| m.is_some_and(|(_, b)| b == a)));
                let wood = parent.and_then(|parent| record.woods.get(parent).cloned().flatten());
                record.woods.push(wood);
                // The appended half belongs to its parent's part solid too
                // (the same append `sync_woods` mirrors for the wood cache).
                if let Some(p) = parent
                    && let Some(parts) = self.building.part_solids.get_mut(&id)
                    && let Some(part) = parts.iter_mut().find(|part| part.elements.contains(&p))
                    && !part.elements.contains(&e)
                {
                    part.elements.push(e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::building_cut_tests::{board, laid_bulk, mid_element, mid_face, total_volume};
    use super::super::building_tests::{centre, wait};
    use super::super::tests::world;
    use super::super::*;
    use creeer_math::glam::DVec3;
    use creeer_sim::items::{Form, Item, Piece};

    #[test]
    fn notched_board_conserves_fea_mass_while_governing_section_shrinks() {
        let (mut w, ada, id) = board();
        let i = w.index(id).expect("built");
        let virgin_mass = w.world.bodies[i].structure.total_mass();
        let virgin_area = w.world.bodies[i]
            .structure
            .section_of(mid_element(&w, id))
            .expect("member")
            .area;
        let axis = {
            let s = &w.world.bodies[i].structure;
            let e = (0..s.element_count())
                .find_map(|e| s.member(e))
                .expect("a member");
            (s.position[e.1] - s.position[e.0]).normalize()
        };
        let up = w.world.bodies[w.index(ada).unwrap()].structure.position[0].normalize();
        let mut last_area = virgin_area;
        for blow in 1..=4 {
            super::super::tools_items_tests3::steer_haft_along(&mut w, ada, axis.cross(up));
            let locked = w.lock_head(ada).expect("axe head");
            let (at, way) = mid_face(&w, id);
            let done = w
                .work_entity(Some(ada), id, (at, way), (100.0, 10.0, &locked))
                .expect("a blow on the board");
            assert!(done.removed_m3 > 0.0);
            let i = w.index(id).expect("built");
            let fea_mass = w.world.bodies[i].structure.total_mass();
            let chips = laid_bulk(&w);
            let solid_mass = total_volume(&w, id) * 800.0;
            let err = (fea_mass + chips - virgin_mass).abs();
            let area = w.world.bodies[i]
                .structure
                .section_of(mid_element(&w, id))
                .expect("member")
                .area;
            eprintln!(
                "blow {blow}: fea={fea_mass:.6} kg, solid={solid_mass:.6} kg, chips={chips:.6} kg, sum={:.6} kg, err={err:.3e}, area={:.6e} ({:.1}% of virgin)",
                fea_mass + chips,
                area,
                100.0 * area / virgin_area
            );
            assert!(err < 1e-6, "blow {blow}: err={err:.3e}");
            assert!(
                area < last_area,
                "blow {blow}: governing section must shrink ({area} vs {last_area})"
            );
            last_area = area;
            wait(&mut w, ada, 2);
        }
        assert!(
            last_area < 0.25 * virgin_area,
            "last_area={last_area} virgin_area={virgin_area} ratio={}",
            last_area / virgin_area
        );
        // Save/load round-trip preserves both FEA node mass and restored element mass.
        let before_mass = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
        let bytes = w.to_save().to_bytes();
        let mut loaded = ServerWorld::from_save(
            creeer_data::Data::base(),
            creeer_sim::save::Save::from_bytes(&bytes).expect("save reads"),
            super::super::tests::terrain(),
        );
        let loaded_mass = loaded.world.bodies[loaded.index(id).unwrap()]
            .structure
            .total_mass();
        assert!((loaded_mass - before_mass).abs() < 1e-9);
        let ada2 = loaded.avatar_of("ada");
        super::super::tools_items_tests::steel_axe(&mut loaded, ada2);
        super::super::tools_items_tests3::steer_haft_along(&mut loaded, ada2, axis.cross(up));
        let locked2 = loaded.lock_head(ada2).expect("axe head");
        let (at, way) = mid_face(&loaded, id);
        let _ = loaded.work_entity(Some(ada2), id, (at, way), (100.0, 10.0, &locked2));
        let after_chips = laid_bulk(&loaded);
        let after_mass = loaded.world.bodies[loaded.index(id).unwrap()]
            .structure
            .total_mass();
        let err5 = (after_mass + after_chips - virgin_mass).abs();
        eprintln!(
            "blow 5 (post-load sever): fea={after_mass:.6} kg, chips={after_chips:.6} kg, err={err5:.3e}"
        );
        assert!(err5 < 1e-6, "post-load blow 5: err={err5:.3e}");
    }

    #[test]
    fn overload_break_partitions_part_solid_and_updates_origin_z() {
        let mut w = world();
        let ada = w.avatar_of("ada");
        wait(&mut w, ada, 60);
        super::super::tools_items_tests::steel_axe(&mut w, ada);
        let me = centre(&w, ada);
        let up = character::plumb(&w.world, me);
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        let ground = w.ground_under(me + east * 1.2);
        // A 3 m, 150x50 mm spruce board split into 3 x 1 m elements: [0,1], [1,2], [2,3].
        let id = w.add_item(
            Item::Piece(
                Piece::solid(
                    "spruce_green",
                    800.0,
                    Form::Block {
                        size: DVec3::new(3.0, 0.15, 0.05),
                    },
                ),
                Vec::new(),
            ),
            ground + up * 0.03,
            true,
        );
        w.make_built(id).expect("a member");
        // Ensure >= 3 elements on the built chain (a 3 m board starts with 4).
        wait(&mut w, ada, 20);
        let orig_mass = w.building.part_solids[&id][0].solid.mass();
        let (mid_el, expected_left_origin, expected_right_origin, left_mid_z, right_mid_z) = {
            let s = &w.world.bodies[w.index(id).expect("built")].structure;
            let chain = super::super::building_cut_gap::part_chain_all(
                s,
                &w.building.part_solids[&id][0].elements,
            );
            assert!(chain.len() >= 3, "got {}", chain.len());
            let k = chain.len() / 2;
            let (left_len, right_s0) = (chain[k - 1].s1, chain[k + 1].s0);
            let right_len = chain.last().unwrap().s1 - right_s0;
            (
                chain[k].e,
                0.0,
                right_s0,
                0.5 * left_len,
                right_s0 + 0.5 * right_len,
            )
        };
        // Snap the middle element via structural break.
        {
            let i = w.index(id).expect("built");
            let body = &mut w.world.bodies[i];
            body.structure.sever(mid_el);
            body.solver.refactor(&body.structure);
            body.wake();
        }
        w.come_apart();
        let pieces: Vec<EntityId> = w
            .building
            .built
            .keys()
            .copied()
            .filter(|b| w.building.part_solids.contains_key(b))
            .collect();
        assert_eq!(pieces.len(), 2, "expected 2 broken pieces: {pieces:?}");
        let (left_id, right_id) = (pieces[0], pieces[1]);
        let left_part = &w.building.part_solids[&left_id][0];
        let right_part = &w.building.part_solids[&right_id][0];
        let mass_sum = left_part.solid.mass() + right_part.solid.mass();
        eprintln!(
            "overload break: orig={orig_mass:.6} kg, left={:.6} kg (origin_z={:.3}), right={:.6} kg (origin_z={:.3}), expected_right_origin={expected_right_origin:.3}, err={:.3e}",
            left_part.solid.mass(),
            left_part.origin_z,
            right_part.solid.mass(),
            right_part.origin_z,
            (mass_sum - orig_mass).abs()
        );
        assert!(
            (mass_sum - orig_mass).abs() <= 1e-9,
            "mass not conserved: {mass_sum} vs {orig_mass}"
        );
        assert!((left_part.origin_z - expected_left_origin).abs() < 1e-9);
        assert!((right_part.origin_z - expected_right_origin).abs() < 1e-9);
        // Both halves can be cleanly notched at their real element mid-stations.
        let axis = {
            let s = &w.world.bodies[w.index(right_id).unwrap()].structure;
            let e = s.member(0).expect("member");
            (s.position[e.1] - s.position[e.0]).normalize()
        };
        let up = w.world.bodies[w.index(ada).unwrap()].structure.position[0].normalize();
        super::super::tools_items_tests3::steer_haft_along(&mut w, ada, axis.cross(up));
        let locked = w.lock_head(ada).expect("axe head");
        for (pid, expected_z) in [(left_id, left_mid_z), (right_id, right_mid_z)] {
            let (at, way) = mid_face(&w, pid);
            let done = w
                .work_entity(Some(ada), pid, (at, way), (100.0, 10.0, &locked))
                .expect("blow on broken half");
            assert!(done.removed_m3 > 0.0, "half {pid:?} lost nothing");
            let part = &w.building.part_solids[&pid][0];
            let cs = part
                .solid
                .slice_section(DVec3::new(0.0, 0.0, expected_z), DVec3::Z)
                .expect("slice at real station");
            assert!(
                cs.area < 0.95 * (0.15 * 0.05),
                "notch on {pid:?} missed station {expected_z} (area={})",
                cs.area
            );
        }
    }
}
