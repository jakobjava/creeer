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
use creeer_materials::{AlloyTable, HotWork, MatterLaw};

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

    /// The hot-work data of `solid` (G3.2 S7), resolved beside its law:
    /// the pack hot-flow entry of its alloy family, else of its dominant
    /// constituent (a drawn bloom's iron), else of its material — with
    /// this composition's sound density and sound yield, and the shed
    /// phase where the composition carries it. `None` where no entry
    /// covers the solid: it never consolidates (no default knee).
    pub fn hot_for_solid(&self, solid: &SolidBody) -> Option<HotWork> {
        if self.alloys.family_domain_refused(&solid.alloy) {
            return None;
        }
        let (entry, sound, ref_yield) = if solid.alloy.is_empty() {
            let row_yield = self.law(&solid.material)?.yield_strength;
            (
                self.alloys.hot_entry(&solid.material)?,
                self.of(&solid.material)?,
                row_yield,
            )
        } else if let Some((family, _)) = self.alloys.family_for(&solid.alloy) {
            (
                self.alloys.hot_entry(&family)?,
                self.alloys.sound_density(&solid.alloy)?,
                self.alloys.family_yield_at(&solid.alloy)?,
            )
        } else {
            let total: f64 = solid.alloy.iter().map(|(_, f)| f).sum();
            if total <= 0.0 {
                return None;
            }
            let (mut inv, mut y) = (0.0, 0.0);
            for (name, share) in &solid.alloy {
                if *share <= 0.0 {
                    continue;
                }
                inv += (share / total) / self.of(name)?;
                y += (share / total) * self.law(name)?.yield_strength;
            }
            if inv <= 0.0 {
                return None;
            }
            (
                self.alloys.hot_entry(self.dominant_name(solid))?,
                1.0 / inv,
                y,
            )
        };
        let shed = entry
            .shed
            .clone()
            .filter(|s| solid.alloy.iter().any(|(n, _)| n == s));
        // The shed phase must carry an engineering row (the lay path
        // reads its density/cp/melting from it and refuses without).
        let shed_density = match &shed {
            Some(name) => self.material(name)?.density,
            None => 0.0,
        };
        Some(HotWork {
            flow: entry.flow.clone(),
            knee_fraction: entry.knee_fraction,
            compaction_k: entry.compaction_k,
            sound_density: sound,
            ref_yield_pa: ref_yield,
            shed,
            shed_density,
            sources: entry.sources.clone(),
        })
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
        // Porosity follows the measured density against the constituents'
        // sound mix, knocked down by the pack curves exactly as the
        // family path does (S7: strength follows consolidation — a
        // compacting bloom's law rises as its density recovers).
        let inv_sound: f64 = laws.iter().map(|(f, l)| f / l.density).sum();
        let sound = if inv_sound > 0.0 {
            1.0 / inv_sound
        } else {
            0.0
        };
        let porosity = if density_kg_m3 > 0.0 && sound > 0.0 {
            (1.0 - density_kg_m3 / sound).clamp(0.0, 0.95)
        } else {
            0.0
        };
        let (fy, fyd, fu, fe, fh, ff) = self.alloys.porosity_factors(porosity);
        let scaled = |pick: &dyn Fn(&MatterLaw) -> f64, k: f64| mean(pick) * k;
        Some(MatterLaw {
            density: density_kg_m3,
            e_par: mean_opt(|l| l.e_par).map(|v| v * fy),
            e_perp: mean_opt(|l| l.e_perp).map(|v| v * fy),
            g_par: mean_opt(|l| l.g_par).map(|v| v * fy),
            f_t_par: scaled(&|l| l.f_t_par, fu),
            f_t_perp: scaled(&|l| l.f_t_perp, fu),
            f_c_par: scaled(&|l| l.f_c_par, fu),
            f_c_perp: scaled(&|l| l.f_c_perp, fu),
            f_m_par: scaled(&|l| l.f_m_par, fu),
            f_v: scaled(&|l| l.f_v, fyd),
            hankinson_n: [hank(0), hank(1), hank(2), hank(3)],
            g_split: scaled(&|l| l.g_split, ff),
            g_cross: scaled(&|l| l.g_cross, ff),
            g_shear: scaled(&|l| l.g_shear, ff),
            r_par: scaled(&|l| l.r_par, ff),
            r_perp: scaled(&|l| l.r_perp, ff),
            tau_par: scaled(&|l| l.tau_par, fyd),
            tau_perp: scaled(&|l| l.tau_perp, fyd),
            hardness: scaled(&|l| l.hardness, fh),
            u_saw: scaled(&|l| l.u_saw, fyd),
            u_bore: scaled(&|l| l.u_bore, fyd),
            saw_rip_factor: mean(&|l| l.saw_rip_factor),
            restitution: mean(&|l| l.restitution),
            bite_across: mean(&|l| l.bite_across),
            bite_with_grain: mean(&|l| l.bite_with_grain),
            flake_thick_share: mean(&|l| l.flake_thick_share),
            flake_aspect: mean(&|l| l.flake_aspect),
            flake_plane_tilt: mean(&|l| l.flake_plane_tilt),
            flake_extent_cap: mean(&|l| l.flake_extent_cap),
            flake_patch_factor: mean(&|l| l.flake_patch_factor),
            yield_strength: scaled(&|l| l.yield_strength, fyd),
            ultimate: scaled(&|l| l.ultimate, fu),
            elongation: (scaled(&|l| l.elongation, fe)).max(0.0),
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
