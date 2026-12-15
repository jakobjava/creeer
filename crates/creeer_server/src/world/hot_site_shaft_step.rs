//! Shaft step mechanics (split from `hot_site_shaft.rs` for the
//! 400-line limit): node exchange, bed feeding, plug-flow descent
//! with outflow routing, and the bloom/slag product books.

use super::hot_site_shaft::ShaftSite;
use super::hot_site_shaft_reduce::kg_of;
use creeer_materials::MaterialTable;
use creeer_math::det;
use creeer_sim::fuel::FuelLump;
use creeer_sim::hearth::{HearthLump, HearthOutput};
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::Bulk;
use creeer_thermal::STEFAN_BOLTZMANN;

impl ShaftSite {
    /// Mean lump temperature of `layer` (its gas temperature when
    /// every lump there has retired spent).
    pub(super) fn layer_lump_temp(&self, layer: usize) -> f64 {
        let (mut sum, mut n) = (0.0f64, 0usize);
        for (k, hl) in self.hearth.lumps.iter().enumerate() {
            if self.hearth.lump_layer(k) == layer {
                sum += hl.lump.temperature_k();
                n += 1;
            }
        }
        if n > 0 {
            #[allow(clippy::cast_precision_loss)]
            let mean = sum / n as f64;
            mean
        } else {
            self.hearth
                .layers
                .get(layer)
                .map_or(293.15, |l| l.temperature_k)
        }
    }

    /// Node radiation exchange (see `step`'s order (2)): the S2
    /// book — net radiation over the bore cross-section against
    /// the layer's mean lump temperature, positive exchange capped
    /// at the parcel's booked radiation (intercepted share, bed
    /// lumps not charged twice), negative refunded to the lumps.
    pub(super) fn exchange_nodes(&mut self, dt: f64, radiation_cap_j: f64) -> f64 {
        let n = self.nodes.len();
        let mut q: Vec<f64> = Vec::with_capacity(n);
        for i in 0..n {
            let layer = self.layer_of_node(i);
            let t_lumps = self.layer_lump_temp(layer);
            let t_node = self.nodes[i].temperature;
            let q_w = self.emissivity
                * STEFAN_BOLTZMANN
                * self.cross_section_m2
                * (det::pow(t_lumps, 4.0) - det::pow(t_node, 4.0));
            q.push(q_w * dt);
        }
        let sum_pos: f64 = q.iter().filter(|v| **v > 0.0).sum();
        let cap = radiation_cap_j.max(0.0);
        let scale = if sum_pos > cap && sum_pos > 0.0 {
            cap / sum_pos
        } else {
            1.0
        };
        let mut total = 0.0f64;
        for (i, &q_raw) in q.iter().enumerate() {
            let qi = if q_raw > 0.0 { q_raw * scale } else { q_raw };
            total += qi;
            if qi < 0.0 && self.nodes[i].mass * self.nodes[i].specific_heat >= 1.0 {
                self.refund_layer(self.layer_of_node(i), -qi);
            }
            let (mass, cp) = (self.nodes[i].mass, self.nodes[i].specific_heat);
            // An emptied node's temperature has no thermal meaning
            // (dividing joules by ~no mass swings it wildly): only
            // nodes with real thermal mass exchange.
            if mass * cp >= 1.0 {
                self.nodes[i].temperature += qi / (mass * cp);
            }
        }
        // Node-to-node face radiation: adjacent inventories
        // exchange radiation across their shared bore face
        // (linearised radiative coefficient, exact two-body
        // exponential approach — energy conserved between the
        // pair, parcel and bed untouched). This replaces the
        // round-0 gas-stream convection: debiting that stream
        // from the layer lumps quenched CO generation (measured:
        // bloom 57.8% -> 6.6%), and editing parcel temperatures
        // drove the parcel solver off its element books
        // (measured round 1: C -0.22 kg / O +0.30 kg over the rig,
        // reproduced in the pure hearth by edits alone).
        for i in 0..n.saturating_sub(1) {
            let (mass_lo, cp_lo) = (self.nodes[i + 1].mass, self.nodes[i + 1].specific_heat);
            let (mass_up, cp_up) = (self.nodes[i].mass, self.nodes[i].specific_heat);
            let (mcp_lo, mcp_up) = (mass_lo * cp_lo, mass_up * cp_up);
            if mcp_lo < 1.0 || mcp_up < 1.0 {
                continue;
            }
            let t_lo = self.nodes[i + 1].temperature;
            let t_up = self.nodes[i].temperature;
            let d_t = t_lo - t_up;
            if d_t == 0.0 {
                continue;
            }
            let g_w_per_k = self.emissivity
                * STEFAN_BOLTZMANN
                * self.cross_section_m2
                * (det::pow(t_lo, 2.0) + det::pow(t_up, 2.0))
                * (t_lo + t_up);
            let frac = 1.0 - det::exp(-g_w_per_k * dt * (1.0 / mcp_up + 1.0 / mcp_lo));
            let q_pair = d_t * (mcp_up * mcp_lo / (mcp_up + mcp_lo)) * frac;
            self.nodes[i].temperature += q_pair / mcp_up;
            self.nodes[i + 1].temperature -= q_pair / mcp_lo;
            total += 0.0; // internal exchange: not booked as external heat
        }
        total
    }

    /// Settles `joules` into layer `layer`'s lumps by mass share.
    pub(super) fn refund_layer(&mut self, layer: usize, joules: f64) {
        let idx: Vec<usize> = (0..self.hearth.lumps.len())
            .filter(|&k| self.hearth.lump_layer(k) == layer)
            .collect();
        let total: f64 = idx
            .iter()
            .map(|&k| self.hearth.lumps[k].lump.mass_kg())
            .sum();
        if total <= 0.0 {
            return;
        }
        for k in idx {
            let share = joules * self.hearth.lumps[k].lump.mass_kg() / total;
            self.hearth.lumps[k].lump.add_sensible_j(share);
        }
    }

    /// Replaces burnt bed carbon from the bottom node's donor
    /// constituent, lump by whole lump (the buffer remainder stays
    /// booked in the node). Fresh lumps seat in the inlet layer.
    pub(super) fn feed_bed(&mut self, out: &HearthOutput, bottom_temp_k: f64) {
        // Donor kg needed per mole of bed carbon burnt, from the
        // donor species' own stoichiometry (derived at attach, R4).
        let per_mol_donor_kg = self.feed_carbon_kgmol / self.feed_carbon_frac;
        self.feed_buffer_kg +=
            (out.oxidised_carbon_mol + out.gasified_carbon_mol) * per_mol_donor_kg;
        let Some(feed_name) = self.feed_constituent.clone() else {
            self.feed_buffer_kg = 0.0;
            return;
        };
        let bottom = self.nodes.len() - 1;
        while self.feed_buffer_kg >= self.lump_kg {
            if kg_of(&self.nodes[bottom], &feed_name) < self.lump_kg {
                break;
            }
            let heat = SolidHeat {
                surface_k: bottom_temp_k,
                core_k: bottom_temp_k,
                moisture_dry: 0.0,
                charred: 1.0,
            };
            if !heat.valid() {
                break;
            }
            deduct_part(&mut self.nodes[bottom], &feed_name, self.lump_kg);
            let lump = FuelLump::new(self.lump_kg, &heat, &self.bed_material, self.lump_radius_m);
            self.hearth.lumps.push(HearthLump {
                lump,
                radius_m: self.lump_radius_m,
                radiation_area_m2: self.lump_radiation_area_m2,
                velocity_scale: 1.0,
            });
            let idx = self.hearth.lumps.len() - 1;
            self.hearth.set_lump_path_fraction(idx, 0.05);
            self.feed_buffer_kg -= self.lump_kg;
            self.book.fed_kg += self.lump_kg;
        }
    }

    /// Plug-flow descent (see module docs): simultaneous pro-rata
    /// splits from the before-state, then merge downwards.
    pub(super) fn descend(&mut self, dt: f64, table: &MaterialTable) {
        let dm = self.params.descent_kg_s * dt;
        if dm <= 0.0 {
            return;
        }
        let n = self.nodes.len();
        let before = self.nodes.clone();
        let mut remaining: Vec<Bulk> = Vec::with_capacity(n);
        let mut moves: Vec<Bulk> = Vec::with_capacity(n);
        for before_i in &before {
            let mut b = before_i.clone();
            let take = dm.min(before_i.mass).max(0.0);
            moves.push(b.split(take));
            remaining.push(b);
        }
        self.route_bottom(&before[n - 1], &moves[n - 1]);
        for i in 0..n {
            let mut nb = remaining[i].clone();
            if i > 0 {
                nb.merge(&moves[i - 1]);
            }
            self.nodes[i] = nb;
        }
        self.reprice_bloom(table);
    }

    /// Routes the bottom outflow by constituent (see module docs).
    /// Entrained slag in the drawn bloom: the slag share of the
    /// bottom node's (slag+metal) mass applied to the slag
    /// outflow (stated v1 rule).
    pub(super) fn route_bottom(&mut self, before_bottom: &Bulk, outflow: &Bulk) {
        if outflow.mass <= 0.0 {
            return;
        }
        let parts: Vec<(String, f64)> = outflow
            .composition
            .iter()
            .map(|(n, s)| (n.clone(), s * outflow.mass))
            .filter(|(_, k)| *k > 0.0)
            .collect();
        let fay_out: f64 = self
            .formation_solids
            .iter()
            .map(|m| part_of(&parts, m))
            .sum();
        let metal_node: f64 = self
            .bloom_metals
            .iter()
            .map(|m| kg_of(before_bottom, m))
            .sum();
        let fay_node: f64 = self
            .formation_solids
            .iter()
            .map(|m| kg_of(before_bottom, m))
            .sum();
        let entrained = if metal_node > 0.0 && fay_node > 0.0 {
            fay_out * fay_node / (fay_node + metal_node)
        } else {
            0.0
        };
        let slag_row = self.params.slag_row.clone();
        let mut bloom_parts: Vec<(String, f64)> = Vec::new();
        let mut slag_parts: Vec<(String, f64)> = Vec::new();
        let mut residue_parts: Vec<(String, f64)> = Vec::new();
        for (name, kg) in &parts {
            if self.bloom_metals.contains(name) {
                bloom_parts.push((name.clone(), *kg));
            } else if self.formation_solids.contains(name) {
                // split below by the entrained share of total fayalite
            } else {
                residue_parts.push((name.clone(), *kg));
            }
        }
        if entrained > 0.0 {
            bloom_parts.push((slag_row.clone(), entrained));
        }
        let slag_rest = fay_out - entrained;
        if slag_rest > 0.0 {
            slag_parts.push((slag_row.clone(), slag_rest));
        }
        if !bloom_parts.is_empty() {
            let b = bulk_from_parts(&bloom_parts, outflow);
            self.bloom.merge(&b);
        }
        if !slag_parts.is_empty() {
            let b = bulk_from_parts(&slag_parts, outflow);
            self.slag.merge(&b);
        }
        if !residue_parts.is_empty() {
            let b = bulk_from_parts(&residue_parts, outflow);
            self.residue.merge(&b);
        }
        self.bloom.phase_fraction_solid = 1.0;
    }

    /// Bloom bulk density from its constituents at the pack
    /// porosity (solid volumes inflated by 1/(1-porosity)).
    pub(super) fn reprice_bloom(&mut self, table: &MaterialTable) {
        self.bloom.phase_fraction_solid = 1.0;
        if self.bloom.mass <= 0.0 {
            return;
        }
        let mut solid_vol = 0.0f64;
        for (name, share) in &self.bloom.composition {
            let kg = share * self.bloom.mass;
            match table.get(name) {
                Some(row) if row.density > 0.0 => solid_vol += kg / row.density,
                _ => return,
            }
        }
        if solid_vol > 0.0 {
            self.bloom.bulk_density =
                self.bloom.mass * (1.0 - self.params.bloom_porosity) / solid_vol;
        }
    }

    /// Slag pool phase from its row's melting interval at its
    /// temperature (liquid share linear in temperature, as the
    /// charge rebuild reads metal rows). The row's interval is
    /// validated at params load (R5); the `None` arms below are
    /// unreachable defensive reads, never silent defaults.
    pub(super) fn refresh_slag_phase(&mut self, table: &MaterialTable) {
        if self.slag.mass <= 0.0 {
            self.slag.phase_fraction_solid = 1.0;
            return;
        }
        let temp_k = self.slag.temperature;
        self.slag.phase_fraction_solid = match table.get(&self.params.slag_row) {
            Some(row) => match row.melting {
                Some(melting) => {
                    let share = if temp_k >= melting.liquidus {
                        1.0
                    } else if temp_k <= melting.solidus {
                        0.0
                    } else {
                        (temp_k - melting.solidus) / (melting.liquidus - melting.solidus)
                    };
                    1.0 - share.clamp(0.0, 1.0)
                }
                None => 1.0,
            },
            None => 1.0,
        };
    }
}

/// Kilograms of `name` in a (name, kg) parts list.
fn part_of(parts: &[(String, f64)], name: &str) -> f64 {
    parts
        .iter()
        .find(|(n, _)| n == name)
        .map_or(0.0, |(_, k)| *k)
}

/// Removes `kg` of `name` from `bulk` (mass/composition renormalised;
/// temperature and heat capacity unchanged).
fn deduct_part(bulk: &mut Bulk, name: &str, kg: f64) {
    let mut parts: Vec<(String, f64)> = bulk
        .composition
        .iter()
        .map(|(n, s)| (n.clone(), s * bulk.mass))
        .collect();
    for (n, k) in parts.iter_mut() {
        if n == name {
            *k = (*k - kg).max(0.0);
        }
    }
    let parts: Vec<(String, f64)> = parts.into_iter().filter(|(_, k)| *k > 0.0).collect();
    let mass: f64 = parts.iter().map(|(_, k)| k).sum();
    bulk.mass = mass;
    bulk.composition = if mass > 0.0 {
        parts.iter().map(|(n, k)| (n.clone(), k / mass)).collect()
    } else {
        Vec::new()
    };
}

/// A bulk of `parts` at `like`'s temperature/cp/grain (a routed
/// share of a real bulk: same matter state).
fn bulk_from_parts(parts: &[(String, f64)], like: &Bulk) -> Bulk {
    let mass: f64 = parts.iter().map(|(_, k)| k).sum();
    Bulk {
        mass,
        composition: if mass > 0.0 {
            parts.iter().map(|(n, k)| (n.clone(), k / mass)).collect()
        } else {
            Vec::new()
        },
        temperature: like.temperature,
        specific_heat: like.specific_heat,
        grain: like.grain,
        bulk_density: like.bulk_density,
        phase_fraction_solid: like.phase_fraction_solid,
    }
}
