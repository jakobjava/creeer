//! A lashing tacked, then finished (G2.10, ADR-0036): one hand holds a part where it is
//! wanted (steady) while the other makes the lashing's first turns, as a lone builder starts a
//! square lashing; those turns hold it once let go, and both hands then draw the rest, making
//! the joint the whole lashing's where its parts lie. The tack is told by what its joint keeps
//! (its turns' hold), so it is known after a save and wherever the structure goes.

use super::building::{UnderWay, Work};
use super::*;
use creeer_physics::structure::{ImplicitSolver, Scheme};

impl ServerWorld {
    /// What fastening `part` at `at` with the catalogue's fastener `k` is: a lashing tacked
    /// there (by an older save's rule) finished, anything else fastened whole. Refused unless the
    /// parts touch there.
    pub(super) fn fastening_work(
        &self,
        part: EntityId,
        at: DVec3,
        k: usize,
    ) -> Result<Work, String> {
        let fastener = &self.building.fasteners[k];
        let lashing = matches!(
            fastener.kind,
            creeer_building::fasteners::Kind::Lashing { .. }
        );
        // A lashing tacked before (an older save's) is finished; anything else is fastened whole,
        // held or not: held, the hands keep it still while the other works (`hands.rs`; G2.10,
        // the user: "i cant get things to fasten").
        if lashing && self.tack_near(part, at, k).is_some() {
            return Ok(Work::Finish);
        }
        self.touching_at(part, at)?;
        Ok(Work::Fasten)
    }

    /// The joint of built structure `id` nearest `at` (within reach of it), if it is a tack of
    /// the catalogue's fastener `k` (a lashing).
    pub(super) fn tack_near(&self, id: EntityId, at: DVec3, k: usize) -> Option<usize> {
        let e = self.joint_near(id, at).ok()?;
        let kept = (self.world.bodies[self.index(id)?].structure).joint_withdrawal(e)?;
        let materials = self.building.materials.as_ref()?;
        let tacked = self.building.fasteners.get(k)?.tacked()?;
        let tack = tacked.lashing_withdrawal(materials).ok()??;
        ((kept / tack - 1.0).abs() < 1e-9).then_some(e)
    }

    /// A tack finished, its time up: if its maker still reaches it, its joint made anew with
    /// the whole lashing where its parts lie now (to a standing tree's stem, if it was).
    pub(super) fn finish_due(&mut self, by: EntityId, u: &UnderWay) -> Result<(), String> {
        let i = self.index(u.part).ok_or("it is gone")?;
        self.within_reach(by, u.at)?;
        let e = (self.tack_near(u.part, u.at, u.fastener)).ok_or("no tack there to finish")?;
        let whole = self.building.fasteners[u.fastener].clone();
        let s = &self.world.bodies[i].structure;
        let (a, b) = s.joint_ends(e).ok_or("no tack there to finish")?;
        let tree = self.tied_tree(i, a).or_else(|| {
            (s.held_fast(a))
                .then(|| self.tree_holding(s.position[a]))
                .flatten()
                .and_then(|tid| self.trees.rooted.get(&tid).copied())
        });
        let pb = s.position[b];
        if let Some(root) = tree {
            // To a tree: through the stem solid as the other member, as it lies now.
            let tree = self
                .solids
                .stems
                .get(&root)
                .copied()
                .ok_or("that tree is gone")?;
            let root = self
                .ensure_rooted(tree)
                .ok_or("that tree is not materialised")?;
            self.make_built(u.part)?;
            let c = self.crossing(
                None,
                u.part,
                super::building::crossing::Against::Stem(root),
                pb,
            )?;
            let law = self.crossing_law(&c, &whole, (1, 0.0))?;
            let i = self.index(u.part).ok_or("it is gone")?;
            let root_i = self.index(root).expect("rooted");
            let count = self.world.bodies[i].structure.element_count();
            let (node, _, _) = self.node_at(u.part, pb, 0..count)?;
            let pb_node = self.world.bodies[i].structure.position[b];
            let (standing2, stem2) = self.standing(tree).ok_or("that tree is down")?;
            let forest2 = Arc::clone(self.trees.forest.as_ref().ok_or("no trees")?);
            let leaned2 = super::tree_joints::leaned_of(&forest2, &standing2);
            let z2 = (leaned2.conjugate() * (pb_node - standing2.base)).z;
            let axis = super::tree_joints::axis_at(
                &standing2,
                &stem2,
                z2.clamp(0.05, stem2.height - 1e-9),
                leaned2,
            );
            let ground = {
                let s = &mut self.world.bodies[i].structure;
                s.sever(e);
                let ground = s.ground_node(axis);
                s.join(ground, node, &law);
                s.set_support(ground, creeer_physics::structure::Support::Free);
                ground
            };
            let i = self.index(u.part).ok_or("it is gone")?;
            {
                let body = &mut self.world.bodies[i];
                body.solver = ImplicitSolver::new(&body.structure, Scheme::Newmark, DT, 1);
                body.wake();
            }
            let tie = creeer_physics::world::joint::Joint::new(
                &self.world,
                ((i, ground), Some((root_i, 0))),
                (axis, DVec3::X, DVec3::Y),
                creeer_physics::world::joint::Kind::Fixed,
            );
            let mut tie = tie;
            tie.collide = true;
            self.world.join(tie);
            let body = &mut self.world.bodies[i];
            let count = body.structure.element_count();
            if let Some(r) = self.building.built.get_mut(&u.part) {
                r.woods.resize(count, None);
            }
            return Ok(());
        } else {
            let member = |n: usize| {
                (0..s.element_count())
                    .find_map(|m| {
                        s.member(m)
                            .filter(|(x, y, _)| *x == n || *y == n)
                            .map(|(_, _, t)| (n, m, t))
                    })
                    .ok_or("a joint is no part")
            };
            let ends = [member(a)?, member(b)?];
            let law = self.joint_law(u.part, ends, &whole)?;
            let s = &mut self.world.bodies[i].structure;
            s.sever(e);
            s.join(a, b, &law);
        }
        let i = self.index(u.part).ok_or("it is gone")?;
        let body = &mut self.world.bodies[i];
        body.solver = ImplicitSolver::new(&body.structure, Scheme::Newmark, DT, 1);
        body.wake();
        let count = body.structure.element_count();
        if let Some(r) = self.building.built.get_mut(&u.part) {
            r.woods.resize(count, None);
        }
        Ok(())
    }

    /// The hands that hold any of `parts` let go: fastened, the joint holds them (and a part
    /// made a structure has other nodes than the one gripped).
    pub(super) fn hands_off(&mut self, parts: &[EntityId]) {
        let holding: Vec<EntityId> = (self.carrying.iter())
            .filter(|(_, c)| parts.contains(&c.load))
            .map(|(by, _)| *by)
            .collect();
        for by in holding {
            self.let_go(by);
        }
    }
}
