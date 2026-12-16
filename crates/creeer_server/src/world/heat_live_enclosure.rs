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
    /// 10 Hz hot calls): rebuild moved clusters, step each cluster
    /// registry, sync lump heat back into its fuel solids.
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
        self.enclosure_rebuild_clusters(&densities);
        let mut syncs: Vec<(EntityId, creeer_sim::heat_state::SolidHeat)> = Vec::new();
        for cluster in &mut self.heat_live.clusters {
            if cluster.registry.is_empty() {
                continue;
            }
            let _ = cluster.registry.step(step_dt);
            let lookup: Vec<(DVec3, EntityId)> =
                cluster.centres.iter().map(|(e, c)| (*c, *e)).collect();
            for enc in cluster.registry.enclosures() {
                let h = enc.hearth();
                for (centre, hl) in enc.centres().iter().zip(&h.lumps) {
                    if let Some(&(_, entity)) = lookup.iter().find(|(c, _)| c == centre) {
                        syncs.push((entity, hl.lump.heat_state()));
                    }
                }
            }
        }
        for (entity, heat) in syncs {
            if let Some(solid) = self.solids.bodies.get_mut(&entity) {
                solid.heat = heat;
            }
        }
    }

    /// Partitions fuel+cover candidates into contact clusters and
    /// rebuilds only clusters whose matter key moved. Dominant
    /// material, cover candidates, key and heat sync are per
    /// cluster: a distant timber house neither excludes nor
    /// rebuilds a charcoal clamp (round-1 R-B3).
    fn enclosure_rebuild_clusters(&mut self, densities: &Densities) {
        // Formed-chamber boards are machine matter in motion, not
        // pile fuel/cover: as candidates their moving centres churn
        // the cluster key every second (measured: a full registry
        // rebuild ~30 ms per churn, R-B4 perf gate). They re-enter
        // candidacy the tick their assembly drops.
        let boards: std::collections::BTreeSet<EntityId> = self
            .chambers
            .iter()
            .filter(|a| a.formed)
            .flat_map(|a| [a.free_board, a.fixed_board])
            .collect();
        // Candidates: fuel (reaction solids) + cover (non-fuel near fuel).
        let mut fuel: Vec<(EntityId, String, DVec3, f64)> = Vec::new();
        for (eid, solid) in &self.solids.bodies {
            if boards.contains(eid) {
                continue;
            }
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
            if radius.is_finite() && radius > 0.0 {
                fuel.push((*eid, solid.material.clone(), centre, radius));
            }
        }
        if fuel.is_empty() {
            self.heat_live.clusters.clear();
            return;
        }
        let mut cover: Vec<(EntityId, DVec3, DVec3, f64)> = Vec::new();
        for (eid, solid) in &self.solids.bodies {
            if boards.contains(eid) || fuel.iter().any(|(f, ..)| f == eid) {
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
            let Some((blo, bhi)) = solid.bounds() else {
                continue;
            };
            if near {
                cover.push((*eid, centre, bhi - blo, row.conductivity.at(AMBIENT_K)));
            }
        }
        // Contact graph over candidates (touching sets computed once).
        let mut nodes: Vec<EntityId> = fuel
            .iter()
            .map(|f| f.0)
            .chain(cover.iter().map(|c| c.0))
            .collect();
        nodes.sort_unstable();
        nodes.dedup();
        let sets: BTreeMap<EntityId, Vec<EntityId>> =
            nodes.iter().map(|&e| (e, self.touch_set(e))).collect();
        let mut seen: BTreeMap<EntityId, usize> = BTreeMap::new();
        let mut comps: Vec<Vec<EntityId>> = Vec::new();
        for &start in &nodes {
            if seen.contains_key(&start) {
                continue;
            }
            let id = comps.len();
            let mut members = vec![start];
            seen.insert(start, id);
            let mut head = 0;
            while head < members.len() {
                let a = members[head];
                head += 1;
                for &b in &nodes {
                    if !seen.contains_key(&b) && (sets[&a].contains(&b) || sets[&b].contains(&a)) {
                        seen.insert(b, id);
                        members.push(b);
                    }
                }
            }
            comps.push(members);
        }
        // Per component: rebuild only when its key moved.
        let mut clusters: Vec<Cluster> = Vec::new();
        let mut old = std::mem::take(&mut self.heat_live.clusters);
        for members in comps {
            let comp_fuel: Vec<&(EntityId, String, DVec3, f64)> =
                fuel.iter().filter(|f| members.contains(&f.0)).collect();
            if comp_fuel.is_empty() {
                continue;
            }
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for f in &comp_fuel {
                *counts.entry(f.1.clone()).or_default() += 1;
            }
            let fuel_material = counts
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                .expect("component fuel exists")
                .0
                .clone();
            let mut key: Vec<(EntityId, u32, i64, i64, i64, u8)> = Vec::new();
            for f in &comp_fuel {
                if f.1 != fuel_material {
                    continue;
                }
                let (qx, qy, qz) = key_centre(f.2);
                key.push((f.0, self.solids.bodies[&f.0].revision, qx, qy, qz, 0));
            }
            for c in cover.iter().filter(|c| members.contains(&c.0)) {
                let (qx, qy, qz) = key_centre(c.1);
                key.push((c.0, self.solids.bodies[&c.0].revision, qx, qy, qz, 1));
            }
            key.sort();
            let mut sorted_members = members.clone();
            sorted_members.sort_unstable();
            let kept = old.iter().position(|cl| cl.members == sorted_members);
            if let Some(pos) = kept.filter(|&pos| old[pos].key == key) {
                clusters.push(old.remove(pos));
                continue;
            }
            let prev_rebuilds = kept.map_or(0, |pos| old.remove(pos).rebuilds);
            let Some(fuel_row) = densities.material(&fuel_material) else {
                continue;
            };
            let reaction = fuel_row.reaction.clone().expect("fuel reacts");
            let mut centres: BTreeMap<EntityId, DVec3> = BTreeMap::new();
            let mut lumps: Vec<StackLump> = Vec::new();
            for f in &comp_fuel {
                if f.1 != fuel_material {
                    continue;
                }
                centres.insert(f.0, f.2);
                lumps.push(StackLump {
                    centre: f.2,
                    lump: FuelLump::from_solid(&self.solids.bodies[&f.0], fuel_row, f.3),
                    radius_m: f.3,
                    on_nonfuel_support: self.lump_supported(f.2, f.3, f.0),
                });
            }
            let comp_cover: Vec<&(EntityId, DVec3, DVec3, f64)> =
                cover.iter().filter(|c| members.contains(&c.0)).collect();
            let cover_pieces: Vec<CoverPiece> = comp_cover
                .iter()
                .map(|c| CoverPiece {
                    centre: c.1,
                    radius_m: c.2.length() * 0.5,
                })
                .collect();
            let cover_thickness = comp_cover
                .iter()
                .map(|c| c.2.x.min(c.2.y).min(c.2.z))
                .fold(f64::INFINITY, f64::min);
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
                cover_conductivity_w_per_m_k: comp_cover
                    .first()
                    .map_or(self.heat_live.defaults.cover_conductivity_w_per_m_k, |c| {
                        c.3
                    }),
                ambient_k: AMBIENT_K,
                pressure_pa: AMBIENT_PA,
                oxygen_mole_fraction: 0.21,
                reaction,
                emissivity: fuel_row.emissivity,
                walls: Vec::new(),
            };
            let mut registry = EnclosureRegistry::default();
            registry.rebuild(spec);
            clusters.push(Cluster {
                members: sorted_members,
                key,
                centres,
                registry,
                rebuilds: prev_rebuilds + 1,
            });
        }
        self.heat_live.clusters = clusters;
    }
}

/// One contact cluster's live enclosure state (per-pile registry,
/// matter key and heat-sync centres; rebuilds counted for tests).
#[derive(Debug)]
pub(super) struct Cluster {
    pub(super) members: Vec<EntityId>,
    pub(super) key: Vec<(EntityId, u32, i64, i64, i64, u8)>,
    pub(super) centres: BTreeMap<EntityId, DVec3>,
    pub(super) registry: EnclosureRegistry,
    pub(super) rebuilds: u64,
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
    pub(super) rod_place_tolerance_m: f64,
}

#[derive(serde::Deserialize)]
struct HeatDef {
    cover_thickness_m: f64,
    cover_conductivity_w_per_m_k: f64,
    support_slack_m: f64,
    cover_reach_m: f64,
    contact_margin_m: f64,
    rod_place_tolerance_m: f64,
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
            rod_place_tolerance_m: def.rod_place_tolerance_m,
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
            self.rod_place_tolerance_m,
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
