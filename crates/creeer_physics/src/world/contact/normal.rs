//! The contacts' normal forces: each contact's law at its penetration (`law.rs`, `patch.rs`).

use super::{Contacts, Law, MATRIX_DEPTH, Side};
use crate::structure::group::MemberState;
use creeer_math::glam::DVec3;
use std::sync::{Mutex, MutexGuard, PoisonError};

impl Contacts {
    /// The gaps of all contacts at `states`.
    pub(super) fn gaps(&self, states: &[MemberState<'_>]) -> Vec<f64> {
        (0..self.list.len())
            .map(|i| self.gap_and_slip(i, states).0)
            .collect()
    }

    /// The stored energy of the normal forces at `gaps` (and, over curved ground, the depths
    /// `measured` at each patch's points, `Self::measured_depths`), each contact's normal
    /// force (N), and if `points`, the forces at each patch's measured points (N; none on a
    /// plane; only the gradient needs them).
    pub(super) fn normal_forces(
        &self,
        gaps: &[f64],
        measured: &[Vec<f64>],
        points: bool,
    ) -> (f64, Vec<f64>, Vec<Vec<f64>>) {
        let mut forces = vec![0.0; gaps.len()];
        let mut energy = 0.0;
        for (i, c) in self.list.iter().enumerate() {
            if let Law::Hertz(h) = c.law {
                energy += h.energy(-gaps[i]);
                forces[i] = h.force(-gaps[i]);
            }
        }
        // A patch's law minimises over the face's motion (`patch.rs`): the line search's
        // energy at a state and the gradient there after ask for the same depths twice.
        let mut memo = self.memo.lock();
        memo.resize_with(self.patches.len(), || None);
        let mut at_points = Vec::with_capacity(self.patches.len());
        for ((p, last), measured) in self.patches.iter().zip(memo.iter_mut()).zip(measured) {
            let depths: [f64; 4] = std::array::from_fn(|k| -gaps[p.first + k]);
            #[allow(clippy::float_cmp)] // the very same depths
            let same = last
                .as_ref()
                .is_some_and(|r| r.depths == depths && r.measured == *measured);
            if !same {
                let (energy, forces, sigma) = match last {
                    Some(r) => {
                        p.evaluate_from(depths, measured, p.predict((r.sigma, r.depths), depths))
                    }
                    None => p.evaluate_on(depths, measured),
                };
                *last = Some(Remembered {
                    depths,
                    measured: measured.clone(),
                    energy,
                    forces,
                    sigma,
                    points: None,
                });
            }
            let r = last.as_mut().expect("remembered");
            energy += r.energy;
            forces[p.first..p.first + 4].copy_from_slice(&r.forces);
            if points {
                let sigma = r.sigma;
                at_points.push(
                    r.points
                        .get_or_insert_with(|| p.point_forces(depths, measured, sigma))
                        .clone(),
                );
            }
        }
        (energy, forces, at_points)
    }

    /// The stiffness of contact `i`'s normal force for the step's matrix: the law's at the
    /// penetration the step is expected to end at. A contact pressed in at the start rests
    /// near its depth there (taking the deeper prediction without contact overstated a
    /// resting Hertz contact's stiffness: a bridge on its piers needed 19 iterations instead
    /// of 10); one about to close may reach the prediction or a step's travel at its
    /// approach speed.
    pub(super) fn matrix_stiffness(&self, i: usize, gap_start: f64, h: f64) -> f64 {
        let c = &self.list[i];
        match c.law {
            Law::Hertz(law) => {
                let depth = if gap_start < 0.0 {
                    -gap_start
                } else {
                    (-c.gap_hat).max(-c.approach * h)
                };
                law.stiffness(depth.max(MATRIX_DEPTH))
            }
            Law::Patch { patch, vertex } => self.patches[patch].vertex_stiffness(vertex),
        }
    }
}

impl Contacts {
    /// A face's stiffness between its corners where it presses at `depths` (its points at
    /// `measured` over curved ground), with its dashpot's exact form (on a plane: Σ c·w·wᵀ
    /// over the points pressed at the step's start, which damp for the whole step, lifted or
    /// not: left out of a lifted face's matrix, Newton missed most of a rock's stiffness against
    /// the ramp, F6); `None` for neither.
    pub(super) fn face_pair(
        &self,
        p: usize,
        depths: [f64; 4],
        measured: &[f64],
    ) -> Option<[[f64; 4]; 4]> {
        let pressed = depths.iter().chain(measured).any(|d| *d > 0.0);
        let form = self
            .face_dashpots
            .get(p)
            .map(super::dashpot::FaceDashpot::form)
            .filter(|f| f.iter().flatten().any(|x| *x != 0.0));
        let mut pair = match (pressed, form) {
            (true, _) => {
                self.patches[p].tangent(depths, measured, self.sigma_at(p, depths, measured))
            }
            (false, Some(_)) => [[0.0; 4]; 4],
            (false, None) => return None,
        };
        for (row, add) in pair.iter_mut().zip(form.unwrap_or_default()) {
            row.iter_mut()
                .zip(add)
                .for_each(|(a, b)| *a += b / self.beta);
        }
        Some(pair)
    }
}

/// A patch's last result: its corner depths and measured ones, energy, corner forces and
/// the forces at its measured points.
#[derive(Debug)]
pub(super) struct Remembered {
    depths: [f64; 4],
    measured: Vec<f64>,
    energy: f64,
    forces: [f64; 4],
    sigma: creeer_math::glam::DVec3,
    points: Option<Vec<f64>>,
}

/// The last result of each patch's law. Valid for one step (a patch's search starts from
/// where the step began); a copy starts empty.
#[derive(Debug, Default)]
pub(super) struct Memo(Mutex<Vec<Option<Remembered>>>);

impl Clone for Memo {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Memo {
    fn lock(&self) -> MutexGuard<'_, Vec<Option<Remembered>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Contacts {
    /// Patch `p`'s motion σ at corner depths `depths` (and `measured`) if its law was last
    /// evaluated there (true), else a guess from where it was (false).
    pub(super) fn sigma_at(&self, p: usize, depths: [f64; 4], measured: &[f64]) -> (DVec3, bool) {
        let memo = self.memo.lock();
        let patch = &self.patches[p];
        match memo.get(p).and_then(Option::as_ref) {
            #[allow(clippy::float_cmp)] // the very same depths
            Some(r) if r.depths == depths && r.measured == measured => (r.sigma, true),
            Some(r) => (patch.predict((r.sigma, r.depths), depths), false),
            None => (patch.guess(depths), false),
        }
    }
}

impl Contacts {
    /// The elastic energy of each point contact and each face at `states` (J), with the
    /// (member, node) of its sides (none for fixed geometry): what the step leaves in them.
    pub fn energies(&self, states: &[MemberState<'_>]) -> Vec<(Sides, f64)> {
        let node = |side: Side| match side {
            Side::Node { member, node, .. } => Some((member, node)),
            Side::Fixed(_) => None,
        };
        let geometry = self.geometry(states);
        let (gaps, measured) = (geometry.gaps(), &*geometry.measured);
        let mut out = Vec::new();
        for (i, c) in self.list.iter().enumerate() {
            if let Law::Hertz(h) = c.law {
                out.push(((node(c.a), node(c.b)), h.energy(-gaps[i])));
            }
        }
        if !self.rigid_faces.is_empty() {
            debug_assert!(self.patches.is_empty());
            for (p, m) in self.rigid_faces.iter().zip(measured) {
                let depths = std::array::from_fn(|k| -gaps[p.first + k]);
                let c = &self.list[p.first];
                out.push(((node(c.a), node(c.b)), p.energy(depths, m)));
            }
            return out;
        }
        // A face's as its law was last evaluated, where that was at these depths (the step's
        // last trial: its end), else evaluated again.
        let memo = self.memo.lock();
        for (k, (p, measured)) in self.patches.iter().zip(measured).enumerate() {
            let depths: [f64; 4] = std::array::from_fn(|k| -gaps[p.first + k]);
            #[allow(clippy::float_cmp)] // the very same depths
            let energy = match memo.get(k).and_then(Option::as_ref) {
                Some(r) if r.depths == depths && r.measured == *measured => r.energy,
                _ => p.evaluate_on(depths, measured).0,
            };
            let c = &self.list[p.first];
            out.push(((node(c.a), node(c.b)), energy));
        }
        out
    }

    /// Sets the elastic energy the last step left in these contacts, found anew (`energies`).
    pub fn set_left(&mut self, energy: Option<f64>) {
        self.left = energy;
    }

    /// Sets which members are new to the world this step (`Body::born`, by member).
    pub fn set_born(&mut self, born: Vec<bool>) {
        self.born = born;
        self.owed = None;
    }

    /// What the contacts of members new to the world held when first measured in this step (at
    /// the laws it resolves), as far as they still hold it at `states` (J): energy that never
    /// existed (the body was put there pressed in), which may never become motion. Each
    /// contact owes the least of what it held then and holds now: what it gains since is the
    /// motion's. None without such members.
    pub fn owed_energy(&mut self, states: &[MemberState<'_>]) -> f64 {
        if !self.born.contains(&true) {
            return 0.0;
        }
        let now = self.energies(states);
        let born = &self.born;
        let new = |side: Option<(usize, usize)>| side.is_some_and(|(m, _)| born[m]);
        let held = self.owed.get_or_insert_with(|| {
            (now.iter().enumerate())
                .filter(|(_, ((a, b), e))| (new(*a) || new(*b)) && *e > 0.0)
                .map(|(k, (_, e))| (k, *e))
                .collect()
        });
        held.iter().map(|&(k, e)| e.min(now[k].1)).sum()
    }
}

/// The (member, node) of a contact's two sides, none for fixed geometry.
pub type Sides = (Option<(usize, usize)>, Option<(usize, usize)>);
