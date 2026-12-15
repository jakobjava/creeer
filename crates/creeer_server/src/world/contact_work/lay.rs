//! Laying removed matter (split from `contact_work.rs` for the 400-line rule): wood
//! chips and bark strips as loose `Bulk`/`Piece` matter at the cut.

use super::*;

impl ServerWorld {
    /// Lays `mass` kg of wood chips/sawdust of `material` at `at`.
    pub(in crate::world) fn lay_wood_chips(
        &mut self,
        material: &str,
        density: f64,
        mass: f64,
        at: DVec3,
    ) {
        self.lay_bulk(material, density, mass, at, 0.03, 0.35, 2700.0, 0.0);
    }

    /// The loose-matter composition a solid's removed matter lays with:
    /// its alloy composition where it was born from a pool (round-1
    /// item 3 — chips off a casting must stay inside the material
    /// system, not leave as the synthesised id no row resolves), else
    /// the single material.
    pub(in crate::world) fn composition_of(&self, solid: &SolidBody) -> Vec<(String, f64)> {
        if solid.alloy.is_empty() {
            vec![(solid.material.clone(), 1.0)]
        } else {
            solid.alloy.clone()
        }
    }

    /// Lays `mass` kg of loose `material` at `at` (offset `side_m` along
    /// the ground's tangent): wood chips or stone grit, removed mass whole.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn lay_bulk(
        &mut self,
        material: &str,
        density: f64,
        mass: f64,
        at: DVec3,
        grain: f64,
        pack: f64,
        specific_heat: f64,
        side_m: f64,
    ) {
        self.lay_bulk_composition(
            &[(material.to_owned(), 1.0)],
            density,
            mass,
            at,
            grain,
            pack,
            specific_heat,
            side_m,
        );
    }

    /// Lays a hot blow's shed trapped phase (S7 compaction: slag squeezed
    /// out of a consolidating bloom) as loose droplets at `at`, each at
    /// the struck surface's temperature with its phase read from the
    /// phase's own melting interval — the droplets land, pool and freeze
    /// as ordinary bulk matter.
    pub(in crate::world) fn lay_shed_droplets(
        &mut self,
        shed: &[(String, f64)],
        at: DVec3,
        surface_k: f64,
    ) {
        let up = character::plumb(&self.world, at);
        let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        for (i, (name, kg)) in shed.iter().enumerate() {
            if *kg <= 0.0 {
                continue;
            }
            // The shed phase's row is required (the resolver only sheds
            // phases with one): a missing row refuses loudly here rather
            // than inventing density/cp/phase (LAWS 2, round-1 minor 3).
            let m = self
                .items
                .densities
                .as_ref()
                .and_then(|d| d.material(name))
                .unwrap_or_else(|| {
                    panic!("shed phase {name} has no material row: refusing to invent its density")
                });
            // Liquid share across the phase's melting interval; the bulk
            // books the solid share.
            let liquid = match m.melting {
                Some(melt) if melt.liquidus > melt.solidus => {
                    ((surface_k - melt.solidus) / (melt.liquidus - melt.solidus)).clamp(0.0, 1.0)
                }
                Some(melt) => {
                    if surface_k < melt.solidus {
                        0.0
                    } else {
                        1.0
                    }
                }
                None => 0.0,
            };
            let (density, cp, phase) = (m.density, m.specific_heat.at(surface_k), 1.0 - liquid);
            #[allow(clippy::cast_precision_loss)]
            let offset = 0.05 + 0.04 * i as f64;
            let bulk = Item::Bulk(Bulk {
                mass: *kg,
                composition: vec![(name.clone(), 1.0)],
                temperature: surface_k,
                specific_heat: cp,
                grain: 0.004,
                bulk_density: density,
                phase_fraction_solid: phase,
            });
            self.lay(
                bulk,
                at + side * offset + up * 0.02,
                DQuat::from_rotation_arc(DVec3::Z, up),
            );
        }
    }

    /// [`Self::lay_bulk`] at an explicit composition (an alloy casting's
    /// chips, `composition_of`).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn lay_bulk_composition(
        &mut self,
        composition: &[(String, f64)],
        density: f64,
        mass: f64,
        at: DVec3,
        grain: f64,
        pack: f64,
        specific_heat: f64,
        side_m: f64,
    ) {
        if mass <= 0.0 {
            return;
        }
        let bulk = Item::Bulk(Bulk {
            mass,
            composition: composition.to_vec(),
            temperature: 288.15,
            specific_heat,
            grain,
            bulk_density: pack * density,
            phase_fraction_solid: 1.0,
        });
        let up = character::plumb(&self.world, at);
        let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        self.lay(
            bulk,
            at + side * side_m,
            DQuat::from_rotation_arc(DVec3::Z, up),
        );
    }

    /// [`Self::lay_bark_strips`] at the sizing clamp's floor patch (0.10 m).
    pub(in crate::world) fn lay_bark_strip(&mut self, wood: &str, mass: f64, at: DVec3) {
        let density = self.items.densities.as_ref().and_then(|d| d.of(wood));
        self.lay_bark_strips(wood, mass, at, 0.10, density);
    }

    /// Bounded bast strips (≤ patch diameter, total = removed mass whole);
    /// no bast row ⇒ bulk chips of the wood (`lay_bulk` mirror).
    pub(in crate::world) fn lay_bark_strips(
        &mut self,
        wood: &str,
        mass: f64,
        at: DVec3,
        radius: f64,
        density: Option<f64>,
    ) {
        if mass.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return;
        }
        let bast = self.items.densities.as_ref().and_then(|d| {
            let bast = d.material(wood)?.bark_material.as_deref()?;
            Some((bast.to_owned(), d.of(bast)?))
        });
        let Some((bast_name, rho)) = bast else {
            let rho = density
                .or_else(|| self.items.densities.as_ref().and_then(|d| d.of(wood)))
                .unwrap_or(450.0);
            self.lay_wood_chips(wood, rho, mass, at);
            return;
        };
        let width = 0.07;
        let thick = creeer_sim::making::BARK;
        // Patch diameter; radius is sizing-clamped [0.10, 0.28] at the
        // call sites, the clamp's floor covers the wrapper's default.
        let max_len = (2.0 * radius).clamp(0.20, 0.56);
        let total_len = mass / rho / (width * thick);
        let mut count = 1.0;
        while count * max_len < total_len {
            count += 1.0;
        }
        let length = (mass / count) / rho / (width * thick);
        let up = character::plumb(&self.world, at);
        let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        let mut i = 0.0;
        while i < count {
            let offset = 0.18 + i * (width + 0.015);
            let strip = Item::Piece(
                Piece::solid(
                    &bast_name,
                    rho,
                    Form::Block {
                        size: DVec3::new(length, width, thick),
                    },
                ),
                Vec::new(),
            );
            self.lay(
                strip,
                at + side * offset + up * 0.08,
                DQuat::from_rotation_arc(DVec3::Z, up),
            );
            i += 1.0;
        }
    }
}
