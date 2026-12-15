//! The alloy law path over [`super::Densities`] (G3.2 S6, ADR-0056
//! addendum): a born casting's law synthesised from its stored composition
//! (`SolidBody::alloy`), its measured density (porosity) and its recorded
//! cooling rate — `law_for_solid` is the one lookup every solid-law caller
//! reads, falling back to the material row's law for single-material
//! solids and to a mass-weighted constituent mix where no alloy family
//! matches. Surface values (friction, colour) read the dominant
//! constituent, the same matter the casting mostly is.

use super::Densities;
use crate::solid::SolidBody;
use creeer_materials::{AlloyTable, MatterLaw};

impl Densities {
    /// The packs' alloy curves (family synthesis data).
    pub fn alloys(&self) -> &AlloyTable {
        &self.alloys
    }

    /// The synthesised law of a cast composition at a measured cast
    /// `density_kg_m3` (porosity against the sound density) and recorded
    /// `cooling_k_s`: the matching family's curves, else the mass-weighted
    /// constituent laws, else `None`.
    pub fn alloy_law(
        &self,
        composition: &[(String, f64)],
        density_kg_m3: f64,
        cooling_k_s: f64,
    ) -> Option<MatterLaw> {
        // Out of a family's curve domain the synthesis refuses outright
        // (round-1 item 6): no family law, and no weighted fallback
        // quietly substituting other metals' values.
        if self.alloys.family_domain_refused(composition) {
            return None;
        }
        self.alloys
            .law(composition, density_kg_m3, cooling_k_s)
            .or_else(|| self.weighted_law(composition, density_kg_m3))
    }

    /// Pair friction of `head` on `solid` (dimensionless): the workpiece
    /// resolves through its dominant constituent (the `tag_solid`
    /// facade's own rule), so a born casting with a synthesised id —
    /// which names no friction pair — still meets a steel edge at the
    /// steel-on-copper value instead of a frictionless 0.
    pub fn friction_for_solid(&self, head: &str, solid: &SolidBody) -> Option<f64> {
        self.friction(head, self.dominant_name(solid))
    }

    /// The law of `solid`: its synthesised alloy law where it was born
    /// from a pool (alloy stored), else its material row's law — the one
    /// solid-law lookup (contact work, severance, bonds read this).
    pub fn law_for_solid(&self, solid: &SolidBody) -> Option<MatterLaw> {
        if solid.alloy.is_empty() {
            return self.law(&solid.material);
        }
        self.alloy_law(&solid.alloy, solid.density, solid.cooling_rate_k_s)
            .or_else(|| self.law(&solid.material))
    }

    /// The mass-weighted mix of constituent laws (the no-family fallback:
    /// a pool of rows no curve family claims still freezes into a solid
    /// whose strengths are its constituents' shares, never invented).
    /// `None` if any positively-shared constituent has no law.
    fn weighted_law(&self, composition: &[(String, f64)], density_kg_m3: f64) -> Option<MatterLaw> {
        let total: f64 = composition.iter().map(|(_, f)| f).sum();
        if total <= 0.0 || total.is_nan() {
            return None;
        }
        let mut laws: Vec<(f64, MatterLaw)> = Vec::with_capacity(composition.len());
        for (name, share) in composition {
            if *share <= 0.0 {
                continue;
            }
            laws.push((share / total, self.law(name)?));
        }
        if laws.is_empty() {
            return None;
        }
        let mean =
            |pick: &dyn Fn(&MatterLaw) -> f64| laws.iter().map(|(f, l)| f * pick(l)).sum::<f64>();
        let mean_opt = |pick: fn(&MatterLaw) -> Option<f64>| -> Option<f64> {
            laws.iter()
                .try_fold(0.0, |acc, (f, l)| Some(acc + f * pick(l)?))
        };
        let hank = |i: usize| mean(&|l| l.hankinson_n[i]);
        Some(MatterLaw {
            density: density_kg_m3,
            e_par: mean_opt(|l| l.e_par),
            e_perp: mean_opt(|l| l.e_perp),
            g_par: mean_opt(|l| l.g_par),
            f_t_par: mean(&|l| l.f_t_par),
            f_t_perp: mean(&|l| l.f_t_perp),
            f_c_par: mean(&|l| l.f_c_par),
            f_c_perp: mean(&|l| l.f_c_perp),
            f_m_par: mean(&|l| l.f_m_par),
            f_v: mean(&|l| l.f_v),
            hankinson_n: [hank(0), hank(1), hank(2), hank(3)],
            g_split: mean(&|l| l.g_split),
            g_cross: mean(&|l| l.g_cross),
            g_shear: mean(&|l| l.g_shear),
            r_par: mean(&|l| l.r_par),
            r_perp: mean(&|l| l.r_perp),
            tau_par: mean(&|l| l.tau_par),
            tau_perp: mean(&|l| l.tau_perp),
            hardness: mean(&|l| l.hardness),
            u_saw: mean(&|l| l.u_saw),
            u_bore: mean(&|l| l.u_bore),
            saw_rip_factor: mean(&|l| l.saw_rip_factor),
            restitution: mean(&|l| l.restitution),
            yield_strength: mean(&|l| l.yield_strength),
            ultimate: mean(&|l| l.ultimate),
            elongation: mean(&|l| l.elongation),
            grain_size: mean_opt(|l| l.grain_size),
            bark_thickness: None,
            bark_separation: None,
        })
    }

    /// The name carrying the largest share of `solid`'s alloy (its surface
    /// matter), or its material where it carries no alloy.
    fn dominant_name<'a>(&self, solid: &'a SolidBody) -> &'a str {
        solid
            .alloy
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(solid.material.as_str(), |(name, _)| name.as_str())
    }

    /// What a freshly built body of `solid` carries: its dominant matter's
    /// self friction and its (synthesised, for a casting) law's restitution.
    pub fn spawn_surface_solid(&self, solid: &SolidBody) -> (Option<f64>, Option<f64>) {
        (
            self.friction.self_mu(self.dominant_name(solid)),
            self.law_for_solid(solid).map(|l| l.restitution),
        )
    }

    /// Tags a freshly built `body` of `solid` (the `tag` path's solid
    /// instance: a casting's surface values come from its alloy law).
    pub fn tag_solid(&self, body: &mut creeer_physics::world::Body, solid: &SolidBody) {
        let (mu, restitution) = self.spawn_surface_solid(solid);
        if let Some(mu) = mu {
            body.friction = mu;
        }
        if let Some(restitution) = restitution {
            body.restitution = restitution;
        }
    }

    /// The colour of `solid` as drawn: its dominant constituent's, where
    /// it carries an alloy (a synthesised casting id names no pack row).
    pub fn colour_for_solid(&self, solid: &SolidBody) -> Option<[u8; 3]> {
        self.colour(self.dominant_name(solid))
            .or_else(|| self.colour(&solid.material))
    }
}
