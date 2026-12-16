//! Laying removed matter (split from `contact_work.rs` for the 400-line rule): wood
//! chips and bark strips as loose `Bulk`/`Piece` matter at the cut.

use super::resolve::WorkFrame;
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
    /// its alloy composition where born from a pool (chips off a casting
    /// stay in the material system), else the single material.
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

    /// [`Self::lay_bark_strips`] at the floor patch (0.10 m): `thickness`
    /// the stem law's `bark_thickness` the peel was sized from, `density`
    /// the solid's own (kg/m³), for chips where no bast row is stated.
    pub(in crate::world) fn lay_bark_strip(
        &mut self,
        wood: &str,
        mass: f64,
        at: DVec3,
        thickness: Option<f64>,
        density: f64,
    ) -> Result<(), String> {
        self.lay_bark_strips(wood, mass, at, 0.10, thickness, Some(density))
    }

    /// Bounded bast strips (width a torn ribbon, a quarter of the patch
    /// radius — the radius is 1.6× the face width floored at 0.10 m, so
    /// at the floor the face itself was narrower; length ≤ patch
    /// diameter, mass whole): as thick as the stem law's bark layer
    /// (`thickness` m — spruce 8 mm, oak 20 mm). No bast row ⇒ bulk
    /// chips at `density`; none anywhere is a named error, not a density.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn lay_bark_strips(
        &mut self,
        wood: &str,
        mass: f64,
        at: DVec3,
        radius: f64,
        thickness: Option<f64>,
        density: Option<f64>,
    ) -> Result<(), String> {
        if mass.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return Ok(());
        }
        let bast = self.items.densities.as_ref().and_then(|d| {
            let bast = d.material(wood)?.bark_material.as_deref()?;
            Some((bast.to_owned(), d.of(bast)?))
        });
        let Some((bast_name, rho)) = bast else {
            let Some(rho) =
                density.or_else(|| self.items.densities.as_ref().and_then(|d| d.of(wood)))
            else {
                return Err(format!(
                    "laying the peel of {wood}: no density for it in the packs \
                     (missing densities is a load bug, not a density)"
                ));
            };
            self.lay_wood_chips(wood, rho, mass, at);
            return Ok(());
        };
        let Some(thick) = thickness.filter(|t| *t > 0.0 && t.is_finite()) else {
            return Err(format!(
                "laying bark for {wood}: its law states no bark thickness \
                 to lay the strip at"
            ));
        };
        // Ribbon width a quarter of the patch radius (see doc above);
        // length bounded by the patch diameter, as before.
        let width = radius / 4.0;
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
        Ok(())
    }

    /// Lays what one handler pass removed (`removed_m3` m³, `removed_mass`
    /// kg), conserved whole and keyed on the applied cut and the surface
    /// it leaves (GS-2, never an outcome label), per `lay` (see
    /// [`WorkLay`]): a peel lays its bark strip; a hand plane cut leaving
    /// a flaked face lays a flake solid or grit; any other hand removal
    /// lays bulk chips at the hit; a powered removal lays sawdust in the
    /// blade heap or scattered bulk. Returns the hand path's seen note
    /// where the laying itself names one (flake/grit), a named laying
    /// error (a peel that could not be laid), else `None`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lay_removed_matter(
        &mut self,
        lay: WorkLay,
        solid: &SolidBody,
        cut: &SolidCut,
        removed_m3: f64,
        removed_mass: f64,
        hit_world: DVec3,
        frame: &WorkFrame,
        hit: SolidHit,
        edge_local: DVec3,
        law: &creeer_materials::MatterLaw,
        vel: DVec3,
        spin: DVec3,
        density_before: f64,
        composition_before: &[(String, f64)],
        alloy_before: &[(String, f64)],
    ) -> Option<String> {
        let (material_name, density) = (&solid.material, density_before);
        match lay {
            WorkLay::HeapAt(at) => {
                if removed_mass > 0.0 {
                    if let SolidCut::Peel { radius, .. } = cut {
                        return self
                            .lay_bark_strips(
                                material_name,
                                removed_mass,
                                hit_world,
                                *radius,
                                law.bark_thickness,
                                Some(density),
                            )
                            .err();
                    } else {
                        self.lay_sawdust(composition_before, density, removed_mass, at);
                    }
                }
                None
            }
            WorkLay::Scatter => {
                if removed_mass > 0.0 {
                    if let SolidCut::Peel { radius, .. } = cut {
                        return self
                            .lay_bark_strips(
                                material_name,
                                removed_mass,
                                hit_world,
                                *radius,
                                law.bark_thickness,
                                Some(density),
                            )
                            .err();
                    } else {
                        self.lay_bulk_composition(
                            composition_before,
                            density,
                            removed_mass,
                            hit_world,
                            0.03,
                            0.35,
                            2700.0,
                            0.0,
                        );
                    }
                }
                None
            }
            WorkLay::Hand => {
                if let SolidCut::Peel { radius, .. } = cut {
                    return self
                        .lay_bark_strips(
                            material_name,
                            removed_mass,
                            hit_world,
                            *radius,
                            law.bark_thickness,
                            Some(density),
                        )
                        .err();
                }
                if matches!(
                    cut,
                    SolidCut::Plane {
                        surface: FaceSurface::Flaked,
                        ..
                    }
                ) {
                    return Some(self.lay_flake_or_grit(
                        solid,
                        removed_m3,
                        removed_mass,
                        hit_world,
                        frame,
                        hit,
                        edge_local,
                        law,
                        vel,
                        spin,
                        density_before,
                        composition_before,
                        alloy_before,
                    ));
                }
                // Any removal lays its matter whole, however small: the
                // solid has lost the volume either way (LAWS 3).
                if removed_mass > 0.0 {
                    self.lay_bulk_composition(
                        composition_before,
                        density,
                        removed_mass,
                        hit_world,
                        0.03,
                        0.35,
                        2700.0,
                        0.0,
                    );
                }
                None
            }
        }
    }

    /// The hand finish of a flaked plane cut: the removed mass whole at
    /// the hit in the (edge, across, normal) frame -- a flake solid of
    /// exactly the removed volume where the material's grains hold its
    /// margin, else grit bulk. Returns the seen note.
    #[allow(clippy::too_many_arguments)]
    fn lay_flake_or_grit(
        &mut self,
        solid: &SolidBody,
        removed_m3: f64,
        removed_mass: f64,
        hit_world: DVec3,
        frame: &WorkFrame,
        hit: SolidHit,
        edge_local: DVec3,
        law: &creeer_materials::MatterLaw,
        vel: DVec3,
        spin: DVec3,
        density_before: f64,
        composition_before: &[(String, f64)],
        alloy_before: &[(String, f64)],
    ) -> String {
        use creeer_sim::solid::{SolidBase, SolidBody};
        let (material_name, density) = (&solid.material, density_before);
        let n_w = frame.world_dir(hit.normal).normalize_or(DVec3::Z);
        let e0 = frame.world_dir(edge_local);
        let e_w = (e0 - n_w * e0.dot(n_w)).normalize_or(n_w.any_orthonormal_vector());
        let a_w = n_w.cross(e_w);
        let grain = law.grain_size.unwrap_or(0.0);
        // The flake the removed volume was, L × 0.8L × 0.2L: ellipsoid
        // volume (π/6)·0.16·L³, which a lump cell measures exactly.
        let flake_len = creeer_math::det::cbrt(removed_m3 / (std::f64::consts::PI / 6.0 * 0.16));
        let crumbles =
            grain > 0.1 * 0.2 * flake_len || removed_m3 < creeer_sim::solid::clip::MIN_CELL_VOL;
        let mut note = None;
        if !crumbles {
            let half = DVec3::new(flake_len * 0.5, flake_len * 0.4, flake_len * 0.1);
            let mut flake = SolidBody::from_base(
                SolidBase::Lump {
                    half,
                    surface: FaceSurface::Natural,
                },
                material_name,
                density,
                None,
            );
            // The flake is the parent's severed matter: heat state is
            // intensive, so inheriting it scales carried enthalpy by the
            // mass share (G3.2 step 2; a cold-born flake invented matter).
            flake.heat = solid.heat;
            flake.alloy = alloy_before.to_vec();
            flake.cooling_rate_k_s = solid.cooling_rate_k_s;
            let spot = hit_world + n_w * (flake_len * 0.1 + 0.01) + a_w * 0.05;
            let fturn =
                DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(e_w, a_w, n_w)).normalize();
            if let Some(mut body) = super::super::solids::body_for_solid(
                &flake,
                spot,
                fturn,
                self.items.densities.as_ref(),
            ) {
                body.structure.velocity[0] = vel + spin.cross(spot - frame.pos);
                body.structure.angular_velocity[0] = spin;
                body.solver.reset_history(&body.structure);
                let piece = creeer_sim::making::piece_of(&flake, grain);
                let fid = self.add_unlifted(body);
                self.solids.bodies.insert(fid, flake);
                note = Some(format!(
                    "a flake came off: {}",
                    creeer_sim::items::kit::describe(&Item::Piece(piece, Vec::new()))
                ));
            }
        }
        note.unwrap_or_else(|| {
            self.lay_bulk_composition(
                composition_before,
                density,
                removed_mass,
                hit_world,
                grain,
                0.6,
                800.0,
                0.12,
            );
            "it crumbled to grit".to_owned()
        })
    }
}
