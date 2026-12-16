//! Live enclosure feed (G3.2 live hook, research 5.1/5.5/7.2): the
//! step-4 registry fed from hosted matter. Fuel lumps are reaction-
//! row solids (the pile's logs: centre/radius from the solid, the
//! lump born from its heat state), cover pieces are non-fuel solids
//! near the pile (bounding spheres, the cheap query of 7.2), and
//! ports come from coverage alone — deliberately open patches are
//! uncovered samples at base/top, so no vent entities are stated.
//! Rebuilt only when the matter key moves (entity set, solid
//! revisions, quantised centres); stepped at the parked 1 Hz rate
//! (the same step at dt = 1 s, step 9's measured-rate pattern —
//! 12 h divergence 0.04 % there), with lump heat synced back into
//! the solids each step. One fuel material per rebuild (the
//! registry's stated v1 limit): the dominant pile material wins.
//! Walls (step 7) stay rig-stated: no wall solids feed this path.

use super::heat_live::{AMBIENT_K, AMBIENT_PA, CONTACT_BAND_M};
use super::*;
use creeer_data::Data;
use creeer_data::merge::{Step, ron_list};
use creeer_math::glam::DVec3;
use creeer_sim::enclosure::{CoverPiece, EnclosureRegistry, EnclosureSpec, StackLump};
use creeer_sim::fuel::{FuelLump, equiv_radius};
use creeer_sim::items::kit::Densities;
use std::collections::BTreeMap;

/// Quantised-centre scale for the rebuild key (2 cm grid, m): a pile
/// settling by less than this does not re-form its registry.
const KEY_QUANTUM_PER_M: f64 = 50.0;
/// Fuel material dominance: counts compared then, ties by name.
fn key_centre(c: DVec3) -> (i64, i64, i64) {
    #[allow(clippy::cast_possible_truncation)]
    let q = |v: f64| (v * KEY_QUANTUM_PER_M).round() as i64;
    (q(c.x), q(c.y), q(c.z))
}

impl ServerWorld {
    /// Whether lump `centre` (equiv-sphere radius `r`) rests on
    /// non-fuel matter: the ground surface within the contact band
    /// of the sphere's bottom, or a non-fuel solid below within
    /// bounding-sphere touch. Labelled v1 support geometry.
    fn lump_supported(&self, centre: DVec3, r: f64, fuel: EntityId) -> bool {
        let up = centre.normalize_or(DVec3::Y);
        let ground = self.ground_under(centre);
        let h = (centre - ground).dot(up);
        if h <= r + CONTACT_BAND_M && h >= r - self.heat_live.defaults.support_slack_m {
            return true;
        }
        for (eid, solid) in &self.solids.bodies {
            if *eid == fuel {
                continue;
            }
            let Some((spos, sturn)) = self.pose(*eid) else {
                continue;
            };
            let scentre = spos + sturn * solid.mass_properties().1;
            if (centre - scentre).dot(up) >= 0.0 {
                continue;
            }
            let sr = (solid.bounds().map_or(DVec3::ZERO, |(a, b)| b - a).length()) * 0.5;
            if (centre - scentre).length() <= r + sr + CONTACT_BAND_M {
                return true;
            }
        }
        false
    }

    /// One 1 Hz live-enclosure step (credit accumulated from the
    /// 10 Hz hot calls): rebuild if the matter moved, step the
    /// registry, sync lump heat back into the fuel solids.
    pub(super) fn enclosure_live_step(&mut self, dt: f64) {
        self.heat_live.enclosure_credit_s += dt;
        if self.heat_live.enclosure_credit_s < 1.0 - 1e-9 {
            return;
        }
        let step_dt = self.heat_live.enclosure_credit_s;
        self.heat_live.enclosure_credit_s = 0.0;
        let Some(densities) = self.items.densities.clone() else {
            return;
        };
        self.enclosure_rebuild_if_moved(&densities);
        if self.heat_live.enclosures.is_empty() {
            return;
        }
        let _ = self.heat_live.enclosures.step(step_dt);
        // Heat sync-back by rebuild centre (exact f64 equality):
        // each enclosure's centres parallel its hearth lumps.
        let lookup: Vec<(DVec3, EntityId)> = self
            .heat_live
            .enclosure_centres
            .iter()
            .map(|(e, c)| (*c, *e))
            .collect();
        let mut syncs: Vec<(EntityId, creeer_sim::heat_state::SolidHeat)> = Vec::new();
        for enc in self.heat_live.enclosures.enclosures() {
            let h = enc.hearth();
            for (centre, hl) in enc.centres().iter().zip(&h.lumps) {
                if let Some(&(_, entity)) = lookup.iter().find(|(c, _)| c == centre) {
                    syncs.push((entity, hl.lump.heat_state()));
                }
            }
        }
        for (entity, heat) in syncs {
            if let Some(solid) = self.solids.bodies.get_mut(&entity) {
                solid.heat = heat;
            }
        }
    }

    /// Rebuilds the registry from live matter when its key moved.
    fn enclosure_rebuild_if_moved(&mut self, densities: &Densities) {
        // Fuel candidates: reaction-row solids (entity order).
        let mut fuel: Vec<(EntityId, String, DVec3, f64)> = Vec::new();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for (eid, solid) in &self.solids.bodies {
            let Some(row) = densities.material(&solid.material) else {
                continue;
            };
            if row.reaction.is_none() {
                continue;
            }
            let Some((pos, turn)) = self.pose(*eid) else {
                continue;
            };
            let centre = pos + turn * solid.mass_properties().1;
            let radius = equiv_radius(solid.mass_properties().0, row.density);
            if !(radius.is_finite() && radius > 0.0) {
                continue;
            }
            *counts.entry(solid.material.clone()).or_default() += 1;
            fuel.push((*eid, solid.material.clone(), centre, radius));
        }
        if fuel.is_empty() {
            if !self.heat_live.enclosures.is_empty() {
                self.heat_live.enclosures = EnclosureRegistry::default();
                self.heat_live.enclosure_key.clear();
                self.heat_live.enclosure_centres.clear();
            }
            return;
        }
        // Dominant fuel material (most lumps; ties by name order).
        let fuel_material = counts
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .expect("fuel exists")
            .0
            .clone();
        let Some(fuel_row) = densities.material(&fuel_material) else {
            return;
        };
        let reaction = fuel_row.reaction.clone().expect("fuel reacts");
        // Cover candidates: non-fuel solids near any fuel centre.
        let mut cover_pieces: Vec<CoverPiece> = Vec::new();
        let mut cover_key: Vec<(EntityId, u32, i64, i64, i64, u8)> = Vec::new();
        let mut cover_thickness = f64::INFINITY;
        let mut cover_k: Option<f64> = None;
        for (eid, solid) in &self.solids.bodies {
            if solid.material == fuel_material {
                continue;
            }
            let Some(row) = densities.material(&solid.material) else {
                continue;
            };
            if row.reaction.is_some() {
                continue;
            }
            let Some((pos, turn)) = self.pose(*eid) else {
                continue;
            };
            let centre = pos + turn * solid.mass_properties().1;
            let near = fuel.iter().any(|(_, _, fc, fr)| {
                (centre - *fc).length() <= self.heat_live.defaults.cover_reach_m + fr
            });
            if !near {
                continue;
            }
            let Some((blo, bhi)) = solid.bounds() else {
                continue;
            };
            let extent = bhi - blo;
            let radius = extent.length() * 0.5;
            cover_pieces.push(CoverPiece {
                centre,
                radius_m: radius,
            });
            cover_thickness = cover_thickness.min(extent.x.min(extent.y).min(extent.z));
            if cover_k.is_none() {
                cover_k = Some(row.conductivity.at(AMBIENT_K));
            }
            let (qx, qy, qz) = key_centre(centre);
            cover_key.push((*eid, solid.revision, qx, qy, qz, 1));
        }
        // Rebuild key first (cheap rows only): lump construction
        // (enthalpy curves, support raycasts) runs only on a move.
        let mut key: Vec<(EntityId, u32, i64, i64, i64, u8)> = Vec::new();
        for (eid, material, centre, _) in &fuel {
            if *material != fuel_material {
                continue;
            }
            let solid = &self.solids.bodies[eid];
            let (qx, qy, qz) = key_centre(*centre);
            key.push((*eid, solid.revision, qx, qy, qz, 0));
        }
        key.extend(cover_key.iter().copied());
        key.sort();
        if key == self.heat_live.enclosure_key && !self.heat_live.enclosures.is_empty() {
            return;
        }
        let mut lumps: Vec<StackLump> = Vec::new();
        let mut centres: BTreeMap<EntityId, DVec3> = BTreeMap::new();
        for (eid, material, centre, radius) in &fuel {
            if *material != fuel_material {
                continue;
            }
            let solid = &self.solids.bodies[eid];
            centres.insert(*eid, *centre);
            lumps.push(StackLump {
                centre: *centre,
                lump: FuelLump::from_solid(solid, fuel_row, *radius),
                radius_m: *radius,
                on_nonfuel_support: self.lump_supported(*centre, *radius, *eid),
            });
        }
        let spec = EnclosureSpec {
            lumps,
            cover: cover_pieces,
            inlet_vents: Vec::new(),
            outlet_vents: Vec::new(),
            cover_thickness_m: if cover_thickness.is_finite() && cover_thickness > 0.0 {
                cover_thickness
            } else {
                self.heat_live.defaults.cover_thickness_m
            },
            cover_conductivity_w_per_m_k: cover_k
                .unwrap_or(self.heat_live.defaults.cover_conductivity_w_per_m_k),
            ambient_k: AMBIENT_K,
            pressure_pa: AMBIENT_PA,
            oxygen_mole_fraction: 0.21,
            reaction,
            emissivity: fuel_row.emissivity,
            walls: Vec::new(),
        };
        self.heat_live.enclosures.rebuild(spec);
        self.heat_live.enclosure_key = key;
        self.heat_live.enclosure_centres = centres;
    }
}
/// Heat-live modelling bounds from `data/heat.ron` (LAWS 2: no
/// physical literal in heat code; a missing/broken row refuses at
/// load). Sources per value in the data file header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct HeatDefaults {
    pub(super) cover_thickness_m: f64,
    pub(super) cover_conductivity_w_per_m_k: f64,
    pub(super) support_slack_m: f64,
    pub(super) cover_reach_m: f64,
    pub(super) contact_margin_m: f64,
}

#[derive(serde::Deserialize)]
struct HeatDef {
    cover_thickness_m: f64,
    cover_conductivity_w_per_m_k: f64,
    support_slack_m: f64,
    cover_reach_m: f64,
    contact_margin_m: f64,
}

impl HeatDefaults {
    /// Parses the defaults list text (exactly one row).
    #[allow(dead_code)] // test-facing parse (from_data is production)
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let defs: Vec<HeatDef> = ron_list(text).map_err(|e| format!("heat: {e}"))?;
        let [def] = defs.as_slice() else {
            return Err(format!(
                "heat: expected exactly one defaults row, got {}",
                defs.len()
            ));
        };
        let out = Self::from_def(def);
        out.check()?;
        Ok(out)
    }

    fn from_def(def: &HeatDef) -> Self {
        Self {
            cover_thickness_m: def.cover_thickness_m,
            cover_conductivity_w_per_m_k: def.cover_conductivity_w_per_m_k,
            support_slack_m: def.support_slack_m,
            cover_reach_m: def.cover_reach_m,
            contact_margin_m: def.contact_margin_m,
        }
    }

    /// The shipped defaults row of every pack (`heat` table,
    /// `heat.ron`): later packs replace the row.
    pub(super) fn from_data(data: &Data) -> Result<Self, String> {
        let mut found: Option<Self> = None;
        for step in &data.table("heat", "heat.ron").steps {
            if let Step::File { pack, path, text } = step {
                let origin = format!("{pack}: {path}");
                let defs: Vec<HeatDef> = ron_list(text).map_err(|e| format!("{origin}: {e}"))?;
                for def in &defs {
                    found = Some(Self::from_def(def));
                }
            }
        }
        let out = found.ok_or("heat: no defaults row in any pack")?;
        out.check()?;
        Ok(out)
    }

    fn check(&self) -> Result<(), String> {
        let vals = [
            self.cover_thickness_m,
            self.cover_conductivity_w_per_m_k,
            self.support_slack_m,
            self.cover_reach_m,
            self.contact_margin_m,
        ];
        if vals.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return Err("heat: a default is negative or non-finite".to_owned());
        }
        if !(self.cover_thickness_m > 0.0 && self.cover_reach_m > 0.0) {
            return Err("heat: cover thickness and reach must be positive".to_owned());
        }
        Ok(())
    }
}
