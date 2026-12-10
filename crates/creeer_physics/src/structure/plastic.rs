//! Plasticity and fracture of members (plastic hinges, hardening, strain rate).
//!
//! Plastic flow happens inside the implicit step: a member's energy is the incremental
//! elasto-plastic potential
//!
//! ψ(s) = min over p of ½·(s − p)ᵀ·K·(s − p) + ½·γ·(s − p − ŝ)ᵀ·K·(s − p − ŝ) + Σ Dᵢ(|pᵢ|),
//!
//! with s the member's measures less its permanent deformation, ŝ the same at the step's
//! velocity reference (`Work::s_hat`), γ = c/β the material damping per step, and Dᵢ the
//! plastic work of an increment of each measure (`flow.rs`): its capacity, hardened by
//! the increment and lifted by its strain rate. The capacities at the step's start come from
//! the flow stress σ after the member's plastic strain so far (`Material::flow_stress`):
//! axial N_p = σ·A, torque T_p = τ·Z_t (τ = σ/√3, von Mises), end moments M_p = σ·Z about
//! each axis (plastic section modulus). ψ is convex and smooth, and its gradient
//! K·(s − p*) + γ·K·(s − p* − ŝ) is the member force (elastic plus damping) capped at the
//! capacity, so plastic hinges form and run within the step. After the step the minimiser
//! p* becomes permanent deformation.
//!
//! The damper acts on the elastic strain rate, in series with the plastic slider (as
//! internal friction does in steel): it damps vibration, but no strain rate, however high,
//! lifts the member force above its capacity. A dashpot in parallel would carry a crash
//! load of its own, and the crash energy would go into viscosity instead of plastic work.
//! Completing the square, ψ is the plain elasto-plastic split of v = s − γ/(1+γ)·ŝ with
//! the plastic work divided by 1 + γ.
//!
//! Axial force and bending interact as (N/N_p)² + |M/M_p| ≤ 1 (plastic hinge of a
//! rectangular section): the moment capacities are reduced by the axial force at the start
//! of the step. The two bending axes are capped independently.
//!
//! The accumulated plastic strain (axial strain, hinge rotation spread over the section
//! depth, torsional shear strain over √3) breaks the member once it exceeds the material's
//! elongation at break. Necking is not modelled: past its ultimate strength a member flows
//! on at it until it breaks, where a real bar would lose strength at its narrowest point.
//!
//! **Brittle members** (a material with no elongation at break: wood, stone, concrete, glass,
//! ice; G2.11, `docs/validation/g2p-validation.md`) break in bending at σ·W, the elastic section
//! modulus (bh²/6 for a rectangle), not the plastic one: a modulus of rupture is the stress at
//! failure as if the beam were elastic to the end (*Wood Handbook* ch. 5, ASTM D143), and on Z
//! a plank carried 1.5 times its breaking moment. Their dashpot stays in series: what it adds
//! to a member's force is c·ω of it at a vibration of ω, a percent or two with a timber's own
//! damping (`data/materials/engineering.ron`).

use super::Structure;
use super::element::{Element, MEASURES, Stiffness};
use super::flow::Flow;
use super::step_flows::StepFlows;

/// Where a member's next split starts: each measure's rate-lifted flow w, then its p.
pub(crate) type Guess = [f64; 2 * MEASURES];
use rayon::prelude::*;

/// What happened to the members in one check.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Yielding {
    /// Members that deformed plastically.
    pub yielded: usize,
    /// Members that broke.
    pub broke: usize,
    /// Members whose plastic strain grew by more than [`FLOWING`] (still deforming, not
    /// just touching their capacity).
    pub flowing: usize,
    /// Energy dissipated by plastic flow (J).
    pub work: f64,
}

/// A plastic strain increment per step above which a member counts as flowing.
pub const FLOWING: f64 = 1.0e-6;

impl Element {
    /// How each measure (force or moment) flows plastically in a step of `h` seconds, for
    /// elastic measures `s` at its start: capacities from the flow stress after the plastic
    /// strain so far (`Material::flow_stress`), hardening and strain rate (`flow.rs`).
    pub(crate) fn capacities(&self, s: &[f64; MEASURES], h: f64) -> [Flow; MEASURES] {
        let (caps, force) = self.capacity_values(s);
        let per = self.per_unit();
        std::array::from_fn(|m| {
            let flow = Flow::new(caps[m], &self.material, self.plastic_strain, per[m], h);
            // Near its capacity or flowing, the measure's rate terms are worked out once for the
            // step (`Flow::with_rate`); elsewhere only if it comes to flow.
            if force[m].abs() >= 0.5 * caps[m] || self.flow_rate[m] != 0.0 {
                flow.with_rate()
            } else {
                flow
            }
        })
    }

    /// The capacities alone (N, N·m) for elastic measures `s`, and the forces K·s.
    fn capacity_values(&self, s: &[f64; MEASURES]) -> ([f64; MEASURES], [f64; MEASURES]) {
        let (sec, sy) = (
            &self.section,
            self.material.flow_stress(self.plastic_strain),
        );
        let n_p = sy * sec.area;
        let force = self.stiffness.apply(s);
        let axial = force[0];
        // A joint's slip and its bearing do not share a section: its own interaction is the
        // fasteners' (`Element::pull_capacity`). (A soil spring's skin friction is far below its
        // pressure across: shared, a post's turning lost its springs' hold, ADR-0033.)
        let room = if self.is_joint() {
            1.0
        } else {
            (1.0 - (axial / n_p) * (axial / n_p)).max(0.0)
        };
        // A brittle member breaks in bending at its elastic section modulus (module docs).
        let modulus = if self.brittle() {
            [sec.i_y / sec.extent[1], sec.i_z / sec.extent[0]]
        } else {
            sec.plastic_modulus
        };
        let (my, mz) = (sy * modulus[0] * room, sy * modulus[1] * room);
        let caps = [n_p, sy / 3f64.sqrt() * sec.plastic_torsion, my, my, mz, mz];
        (caps, force)
    }

    /// Whether the member is brittle (module docs): of a material that breaks without
    /// elongating, and no joint (a joint's fasteners have their own law, `fastened.rs`).
    pub(crate) fn brittle(&self) -> bool {
        !self.is_joint() && self.material.elongation <= 0.0
    }

    /// What each measure carries before it flows in a step from elastic measures `s_hat`,
    /// with damping `gamma`: the capacities over 1 + γ, the scaled flows' (`Flow::scaled`)
    /// bit for bit.
    pub(crate) fn limits(&self, s_hat: &[f64; MEASURES], gamma: f64) -> [f64; MEASURES] {
        let mut limits = self.capacity_values(s_hat).0.map(|c| c / (1.0 + gamma));
        // A joint's fasteners pull out before its bearing flows (`fastened.rs`).
        if let Some(pull) = self.pull_capacity(s_hat) {
            limits[0] = limits[0].min(pull / (1.0 + gamma));
        }
        limits
    }

    /// Whether measures `s` split with no plastic part at all: what `plastic_split_from`
    /// finds, by its own comparisons, for every measure within its limit (its first sweeps
    /// with nothing flowing), without the flows.
    fn elastic_at(&self, s: &[f64; MEASURES], limits: &[f64; MEASURES]) -> bool {
        // `Flow::increment_from`'s test: nothing flows at or below the threshold (NaN flows).
        let within = |x: f64, m: usize, k: f64| x.abs() <= limits[m] / k;
        let k = |m: usize, n: usize| self.stiffness.entry(m, n);
        (0..2).all(|m| k(m, m) <= 0.0 || within(s[m], m, k(m, m)))
            && [2, 4].into_iter().all(|pair| {
                let (k11, k12) = (k(pair, pair), k(pair, pair + 1));
                k11 <= 0.0
                    || within(s[pair] + k12 / k11 * (s[pair + 1] - 0.0), pair, k11)
                        && within(s[pair + 1] + k12 / k11 * (s[pair] - 0.0), pair + 1, k11)
            })
    }

    /// Equivalent plastic strain per unit of each measure: axial strain; torsional shear
    /// strain over √3; a hinge rotation θ strains the outer fibre by about θ/2 over a hinge
    /// length of the section depth.
    fn per_unit(&self) -> [f64; MEASURES] {
        let radius = self.section.extent[0].max(self.section.extent[1]);
        let l = self.rest_length;
        [1.0 / l, radius / l / 3f64.sqrt(), 0.5, 0.5, 0.5, 0.5]
    }

    /// The plastic part p* that minimises the elasto-plastic potential at measures `s`, each
    /// measure's rate-lifted flow started from `guess` and leaving its own there
    /// (`Flow::increment_from`); `flows` the step's scaled flows.
    pub(crate) fn plastic_split_from(
        &self,
        s: &[f64; MEASURES],
        flows: &mut StepFlows<'_>,
        guess: &mut Guess,
    ) -> [f64; MEASURES] {
        crate::profile::add(crate::profile::Slot::Splits, 1);
        if self.elastic_at(s, flows.limits) {
            guess[MEASURES..].fill(0.0);
            return [0.0; MEASURES];
        }
        // A joint's fasteners pulling out (`fastened.rs`), their hold scaled as the flows are.
        let pull = (self.pull_capacity(flows.s_hat))
            .map(|c| c / (1.0 + self.material.damping / flows.step.1));
        let flows = &flows.get(self)[1];
        let k = |m: usize, n: usize| self.stiffness.entry(m, n);
        let mut p = [0.0; MEASURES];
        for m in 0..2 {
            if k(m, m) > 0.0 {
                p[m] = match pull {
                    Some(t) if m == 0 => self.pulled(s[0], k(0, 0), t, &flows[0], &mut guess[0]),
                    _ => flows[m].increment_from(s[m], k(m, m), &mut guess[m]),
                };
            }
        }
        // End-moment pairs (a, b) about each axis are coupled by k₁₂: coordinate descent,
        // contracting by (k₁₂/k₁₁)² ≤ ¼ per sweep.
        for pair in [2, 4] {
            let (k11, k12) = (k(pair, pair), k(pair, pair + 1));
            if k11 <= 0.0 {
                continue;
            }
            // From where the last split left the pair.
            p[pair + 1] = guess[MEASURES + pair + 1];
            p[pair] = guess[MEASURES + pair];
            for _ in 0..24 {
                crate::profile::add(crate::profile::Slot::Sweeps, 1);
                let x = s[pair] + k12 / k11 * (s[pair + 1] - p[pair + 1]);
                let a = flows[pair].increment_from(x, k11, &mut guess[pair]);
                let x = s[pair + 1] + k12 / k11 * (s[pair] - a);
                let b = flows[pair + 1].increment_from(x, k11, &mut guess[pair + 1]);
                #[allow(clippy::float_cmp)] // an exact fixed point: nothing changes any more
                let done = a == p[pair] && b == p[pair + 1];
                p[pair] = a;
                p[pair + 1] = b;
                if done {
                    break;
                }
            }
        }
        guess[MEASURES..].copy_from_slice(&p);
        p
    }

    /// The plastic increment p* that minimises ψ (see the module docs) at measures `s`,
    /// with damping `gamma` = c/β relative to the measures `s_hat`, `flows` the member's in
    /// the step (their work divided by 1 + γ: `Flow::scaled`, `Work::flows`).
    pub(crate) fn damped_split(
        &self,
        s: &[f64; MEASURES],
        s_hat: &[f64; MEASURES],
        gamma: f64,
        flows: &mut StepFlows<'_>,
        guess: &mut Guess,
    ) -> [f64; MEASURES] {
        let shift = gamma / (1.0 + gamma);
        let v = std::array::from_fn(|m| s[m] - shift * s_hat[m]);
        self.plastic_split_from(&v, flows, guess)
    }

    /// The potential ψ (elastic, damping and plastic work of the step), the stored elastic
    /// energy, and the member forces K·(s − p*) + γ·K·(s − p* − ŝ); `flows` the member's in
    /// the step.
    pub(crate) fn elastoplastic(
        &self,
        s: &[f64; MEASURES],
        s_hat: &[f64; MEASURES],
        gamma: f64,
        flows: &mut StepFlows<'_>,
        guess: &mut Guess,
    ) -> (f64, f64, [f64; MEASURES]) {
        let p = self.damped_split(s, s_hat, gamma, flows, guess);
        let elastic: [f64; MEASURES] = std::array::from_fn(|m| s[m] - p[m]);
        let rate: [f64; MEASURES] = std::array::from_fn(|m| elastic[m] - s_hat[m]);
        let stored = self.stiffness.energy(&elastic, &elastic);
        let damping = gamma * self.stiffness.energy(&rate, &rate);
        let dissipated = flows.work(self, &p);
        let (spring, dashpot) = (self.stiffness.apply(&elastic), self.stiffness.apply(&rate));
        let force = std::array::from_fn(|m| spring[m] + gamma * dashpot[m]);
        (stored + damping + dissipated, stored, force)
    }

    /// Plastic strain represented by plastic increments `p`.
    pub(crate) fn strain_of(&self, p: &[f64; MEASURES]) -> f64 {
        // A joint fails by its slip (`fastened.rs`): its bearing crushing and turning flow on
        // (a post's soil, pressed and turned, broke its springs long before they slipped).
        let from = if self.is_joint() { 2 } else { 0 };
        p.iter()
            .zip(self.per_unit())
            .skip(from)
            .map(|(p, g)| (p * g).abs())
            .sum()
    }
}

impl Structure {
    /// Makes the plastic flow of the last step permanent (the capacities, damping and
    /// velocity reference the step used are in `work`) and breaks members strained past the
    /// material's elongation at break.
    pub(super) fn yield_members(&mut self, work: &super::solver::Work) -> (Yielding, Vec<usize>) {
        let rotations: Vec<_> = self
            .orientation
            .iter()
            .map(|q| creeer_math::glam::DMat3::from_quat(*q))
            .collect();
        let position = &self.position;
        // Every member on its own, in parallel; the results are summed in member order.
        let splits = self.splits;
        let outcomes: Vec<(Yielding, bool)> = self
            .elements
            .par_iter_mut()
            .zip(&work.s_hat)
            .enumerate()
            .with_min_len(128)
            .map(|(index, (e, s_hat))| {
                if e.broken {
                    return (Yielding::default(), false);
                }
                let s = e.measures(position[e.a], rotations[e.a], position[e.b], rotations[e.b]);
                let gamma = e.material.damping / work.beta;
                // From where the step's last evaluation left each measure's flow.
                let mut guess = work.flow_guess.get(index).copied().unwrap_or_default();
                // The step's flows if it built them (a copy: rare), else built here if needed.
                let (mut flows, mut built) = if work.built[index] {
                    (work.flows[index], true)
                } else {
                    ([[Flow::NEVER; MEASURES]; 2], false)
                };
                let mut step = StepFlows::of(work, index, (&mut flows, &mut built));
                let p = e.damped_split(&s, s_hat, gamma, &mut step, &mut guess);
                // (Before the member changes: the flows are the step's start's.)
                let dissipated = step.work(e, &p);
                e.flow_rate = p.map(|p| p / work.h);
                // Compressed enough to be split (`buckling.rs`), on its elastic part.
                let elastic = std::array::from_fn(|m| s[m] - p[m]);
                let wants = splits && e.wants_split(&elastic);
                if p.iter().all(|v| *v == 0.0) {
                    return (Yielding::default(), wants);
                }
                for (plastic, dp) in e.plastic.iter_mut().zip(&p) {
                    *plastic += dp;
                }
                let strain = e.strain_of(&p);
                e.plastic_strain += strain;
                // A joint lets go at its last slip across, or drawn out (`fastened.rs`).
                let broke = e.plastic_strain > e.material.elongation || e.drawn_free();
                if broke {
                    e.broken = true;
                    e.stiffness = Stiffness::zeroed();
                }
                let drawing = e.is_joint() && p[0] > FLOWING * e.rest_length;
                let y = Yielding {
                    yielded: 1,
                    broke: usize::from(broke),
                    flowing: usize::from(strain > FLOWING || drawing),
                    work: dissipated,
                };
                (y, wants && !broke)
            })
            .collect();
        let wanted = (0..outcomes.len()).filter(|&i| outcomes[i].1).collect();
        let total = outcomes
            .iter()
            .fold(Yielding::default(), |r, (y, _)| Yielding {
                yielded: r.yielded + y.yielded,
                broke: r.broke + y.broke,
                flowing: r.flowing + y.flowing,
                work: r.work + y.work,
            });
        (total, wanted)
    }
}

impl Structure {
    /// How much of its plastic capacity each member uses, for overlays: 0 unloaded, 1 at
    /// yield (max over its ends of (N/N_p)² + |M/M_p|, and |T/T_p|). Broken members: 1.
    pub fn utilization(&self) -> Vec<f64> {
        self.elements
            .iter()
            .map(|e| {
                if e.broken {
                    return 1.0;
                }
                let r = |node: usize| creeer_math::glam::DMat3::from_quat(self.orientation[node]);
                let s = e.measures(self.position[e.a], r(e.a), self.position[e.b], r(e.b));
                let sigma = e.stiffness.apply(&s);
                let caps = e.capacities(&[0.0; MEASURES], 1.0).map(|f| f.capacity);
                let n = sigma[0] / caps[0];
                let ends = (0..2).map(|end| {
                    let (my, mz) = (
                        sigma[2 + end] / caps[2 + end],
                        sigma[4 + end] / caps[4 + end],
                    );
                    n * n + (my * my + mz * mz).sqrt()
                });
                ends.fold((sigma[1] / caps[1]).abs(), f64::max)
            })
            .collect()
    }

    /// Each member's end nodes, a radius to draw it with, and whether it is broken.
    pub fn members(&self) -> Vec<(usize, usize, f64, bool)> {
        self.elements
            .iter()
            .map(|e| {
                (
                    e.a,
                    e.b,
                    e.section.extent[0].max(e.section.extent[1]),
                    e.broken,
                )
            })
            .collect()
    }

    /// Adds a lumped mass (kg) with rotational inertia `inertia` (kg·m², rest frame) to
    /// `node`: cargo, an engine. Do it before making the body's solver.
    pub fn add_mass(&mut self, node: usize, mass: f64, inertia: creeer_math::glam::DMat3) {
        self.mass[node] += mass;
        self.inertia[node] += inertia;
    }

    /// Moves the whole structure, at rest, by `offset`.
    pub fn translate(&mut self, offset: creeer_math::glam::DVec3) {
        for p in self.position.iter_mut().chain(self.rest.iter_mut()) {
            *p += offset;
        }
    }
}
