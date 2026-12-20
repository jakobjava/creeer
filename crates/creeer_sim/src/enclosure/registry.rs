//! The registry impl (research 5.1 formation, 5.5 ports): rebuild
//! from stated matter and the 10 Hz step, split out of `enclosure.rs`
//! for the 400-line limit (the hearth/step pattern).

use super::{
    Enclosure, EnclosureOutput, EnclosureSpec, GRAVITY, LEAK_DISCHARGE_COEFF, PortSet, StackLump,
    VentOpening, WallBuild, WallIsland, combine_port, measure_coverage,
};
use crate::hearth::{Hearth, HearthConfig, HearthLump};
use creeer_materials::elements::atomic_weight;
use creeer_materials::species::R;
use creeer_math::det;
use creeer_math::glam::DVec3;
use creeer_thermal::STEFAN_BOLTZMANN;

impl Enclosure {
    fn step(&mut self, dt: f64) -> EnclosureOutput {
        if self.sleeping() {
            return EnclosureOutput {
                hearth: self.hearth.idle_output(),
                smoke_mol_s: 0.0,
                steam_mol_s: 0.0,
                sleeping: true,
                cavity_to_wall_j: 0.0,
                wall_to_ambient_j: 0.0,
            };
        }
        // Step-7 cavity coupling (operator split, Jacobi at
        // start-of-step temperatures): the contents radiate to the
        // wall inner nodes through the lumped-cavity factors; those
        // exact joules leave the bed lumps (pro-rata lump surface)
        // and are credited to the walls, so the combined
        // solid+gas+wall book closes (see EnclosureOutput).
        let bed_mean = self.hearth.bed_temperature_k();
        let lump_areas: Vec<f64> = self
            .hearth
            .lumps
            .iter()
            .map(|h| 4.0 * std::f64::consts::PI * h.radius_m * h.radius_m)
            .collect();
        let total_area: f64 = lump_areas.iter().sum();
        let mut cavity_j = 0.0;
        let mut per_unit: Vec<f64> = Vec::new();
        if let Some(walls) = &self.walls {
            let bed4 = det::pow(bed_mean, 4.0);
            for i in 0..walls.unit_count() {
                let q = STEFAN_BOLTZMANN
                    * walls.cavity_factor(i)
                    * (bed4 - det::pow(walls.inner_k(i), 4.0))
                    * dt;
                cavity_j += q;
                per_unit.push(q);
            }
        }
        if total_area > 0.0 && cavity_j != 0.0 {
            for (h, a) in self.hearth.lumps.iter_mut().zip(&lump_areas) {
                h.lump.add_sensible_j(-cavity_j * a / total_area);
            }
        }
        if let Some(walls) = &mut self.walls {
            for (i, q) in per_unit.iter().enumerate() {
                walls.receive(i, *q);
            }
        }
        let out = self.hearth.step_ports(
            dt,
            &self.ports.inlet,
            &self.ports.outlet,
            self.ports.draft_pressure_pa,
        );
        let mut wall_j = 0.0;
        if let Some(walls) = &mut self.walls {
            wall_j = walls.step(dt, None);
        }
        let steam_mol_s = out.steam_mol / dt;
        let smoke_mol_s = out.smoke_proxy_mol_s;
        EnclosureOutput {
            hearth: out,
            smoke_mol_s,
            steam_mol_s,
            sleeping: false,
            cavity_to_wall_j: cavity_j,
            wall_to_ambient_j: wall_j,
        }
    }
}

/// The derived registry: enclosures rebuilt from stated matter,
/// stepped at the caller's rate (10 Hz intended, dt stated).
#[derive(Default, Debug)]
pub struct EnclosureRegistry {
    enclosures: Vec<Enclosure>,
}

impl EnclosureRegistry {
    /// Rebuilds every enclosure from `spec` (research 5.1 formation
    /// rule): fuel lumps in mutual contact (centre distance within
    /// the sum of radii) form a component; a component resting on a
    /// non-fuel support shares one hearth. Components without such a
    /// support form nothing. Returns the enclosure count. Rebuild
    /// recomputes coverage, ports, draft and thermal links from the
    /// stated geometry — the only place they are computed.
    pub fn rebuild(&mut self, spec: EnclosureSpec) -> usize {
        assert!(
            spec.cover_thickness_m > 0.0
                && spec.cover_conductivity_w_per_m_k >= 0.0
                && spec.ambient_k > 0.0
                && spec.pressure_pa > 0.0
                && (0.0..=1.0).contains(&spec.oxygen_mole_fraction),
            "a rebuild needs cover data and an ambient"
        );
        let EnclosureSpec {
            lumps,
            cover,
            inlet_vents,
            outlet_vents,
            cover_thickness_m,
            cover_conductivity_w_per_m_k: k_cover,
            ambient_k,
            pressure_pa,
            oxygen_mole_fraction,
            reaction,
            emissivity,
            walls,
        } = spec;
        let n = lumps.len();
        // Contact components, first-appearance order (deterministic).
        let mut comp_id = vec![usize::MAX; n];
        let mut comps: Vec<Vec<usize>> = Vec::new();
        for i in 0..n {
            if comp_id[i] != usize::MAX {
                continue;
            }
            let id = comps.len();
            let mut members = vec![i];
            comp_id[i] = id;
            let mut head = 0;
            while head < members.len() {
                let a = members[head];
                head += 1;
                for b in 0..n {
                    if comp_id[b] == usize::MAX
                        && lumps[a].centre.distance(lumps[b].centre)
                            <= lumps[a].radius_m + lumps[b].radius_m + 1e-9
                    {
                        comp_id[b] = id;
                        members.push(b);
                    }
                }
            }
            comps.push(members);
        }
        let centres: Vec<DVec3> = lumps.iter().map(|l| l.centre).collect();
        let radii: Vec<f64> = lumps.iter().map(|l| l.radius_m).collect();
        let __r0=std::time::Instant::now();
        let (coverage, per_lump_open) = measure_coverage(&centres, &radii, &cover);
        // Vent totals and the draft height.
        let (vent_in_area, vent_in_cd_area) = vent_totals(&inlet_vents);
        let (vent_out_area, vent_out_cd_area) = vent_totals(&outlet_vents);
        let mean_y = |vents: &[VentOpening]| -> f64 {
            if vents.is_empty() {
                0.0
            } else {
                vents.iter().map(|v| v.centre.y).sum::<f64>() / vents.len() as f64
            }
        };
        let temps: Vec<f64> = lumps.iter().map(|l| l.lump.temperature_k()).collect();
        let supported: Vec<bool> = lumps.iter().map(|l| l.on_nonfuel_support).collect();
        // Lumps move into hearths by slot take (no unsafe, no dummy).
        let mut slots: Vec<Option<StackLump>> = lumps.into_iter().map(Some).collect();
        let mut enclosures: Vec<Enclosure> = Vec::new();
        let __r1=std::time::Instant::now();
        for members in comps {
            if !members.iter().any(|&i| supported[i]) {
                continue;
            }
            // Geometry of this component.
            let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
            let (mut lump_vol, mut bed_temp_sum) = (0.0, 0.0);
            for &i in &members {
                let c = centres[i];
                let r = radii[i];
                lo = lo.min(c - DVec3::splat(r));
                hi = hi.max(c + DVec3::splat(r));
                lump_vol += 4.0 / 3.0 * std::f64::consts::PI * r * r * r;
                bed_temp_sum += temps[i];
            }
            let extent = hi - lo;
            let bbox_vol = extent.x * extent.y * extent.z;
            let volume = (bbox_vol - lump_vol).max(0.1 * bbox_vol).max(1e-4);
            let bed_cross = (extent.x * extent.z).max(1e-6);
            let comp_surface: f64 = members
                .iter()
                .map(|&i| 2.0 * std::f64::consts::PI * radii[i] * radii[i])
                .sum();
            let comp_open: f64 =
                members.iter().map(|&i| per_lump_open[i]).sum::<f64>() / members.len() as f64;
            let covered_area = (1.0 - comp_open) * comp_surface;
            let wall_g = k_cover * covered_area / cover_thickness_m;
            // Step 7: stated wall solids replace the stated cover
            // conductance above (the measured links book the loss;
            // the hearth's own wall/radiation books zero — one path,
            // never both). No walls stated: `wall_g` stands exactly
            // as shipped in step 4. (Several components each build
            // an island from the same stated walls — the booked
            // wall leak/sink is duplicated per component and so
            // non-conserving system-wide; pinned by test, a single
            // island is the step-8/server hook's to own — ADR-0065
            // step-7 addendum, fix-round minor 6 option (b).)
            let walls_present = !walls.is_empty();
            let bed_area: f64 = members
                .iter()
                .map(|&i| 4.0 * std::f64::consts::PI * radii[i] * radii[i])
                .sum();
            let mut island = if walls_present {
                Some(WallIsland::new(
                    &walls,
                    &WallBuild {
                        ambient_k,
                        pressure_pa,
                        gravity: GRAVITY,
                        contents_area_m2: bed_area.max(1e-9),
                        contents_emissivity: emissivity,
                        cavity_k: None,
                    },
                ))
            } else {
                None
            };
            let wall_leak = island.as_ref().map_or(0.0, |w| w.leak_area_m2());
            // Draft: buoyancy over the vent height, hot column at the
            // bed mean temperature now (rebuild-time v1 stated limit).
            let vent_h = if !inlet_vents.is_empty() && !outlet_vents.is_empty() {
                (mean_y(&outlet_vents) - mean_y(&inlet_vents)).max(0.0)
            } else {
                extent.y
            };
            let bed_mean = bed_temp_sum / members.len() as f64;
            let m_air = oxygen_mole_fraction * 2.0 * atomic_weight(8) * 1e-3
                + (1.0 - oxygen_mole_fraction) * 2.0 * atomic_weight(7) * 1e-3;
            let rho = |t: f64| pressure_pa * m_air / (R * t);
            let draft = GRAVITY * vent_h * (rho(ambient_k) - rho(bed_mean)).max(0.0);
            // Port areas: this component's share of the global leak is
            // its surface share; vents are stated per rebuild (one
            // enclosure in this slice's rigs — a second component
            // would share the stated vents, recorded as a v1 limit).
            let share = if coverage.stack_surface_m2 > 0.0 {
                comp_surface / coverage.stack_surface_m2
            } else {
                0.0
            };
            // Wall damage books a through-wall leak (step 7): half
            // admits air low, half exhausts high — the crack path in
            // the draft loop, monotone in the damaged fraction and
            // bounded by the total wall face (WallIsland::leak_area_m2).
            let leak_in = coverage.leak_inlet_area_m2 * share + 0.5 * wall_leak;
            let leak_out = coverage.leak_outlet_area_m2 * share + 0.5 * wall_leak;
            let inlet = combine_port(
                vent_in_area,
                if vent_in_area > 0.0 {
                    vent_in_cd_area / vent_in_area
                } else {
                    LEAK_DISCHARGE_COEFF
                },
                leak_in,
            );
            let outlet = combine_port(
                vent_out_area,
                if vent_out_area > 0.0 {
                    vent_out_cd_area / vent_out_area
                } else {
                    LEAK_DISCHARGE_COEFF
                },
                leak_out,
            );
            let ports = PortSet {
                inlet,
                outlet,
                leak_area_m2: leak_in + leak_out,
                draft_pressure_pa: draft,
                vent_height_m: vent_h,
            };
            let cfg = HearthConfig {
                volume_m3: volume,
                ambient_k,
                pressure_pa,
                oxygen_mole_fraction,
                bed_cross_section_m2: bed_cross,
                wall_conductance_w_per_k: if walls_present { 0.0 } else { wall_g },
            };
            // This component's lumps move into its hearth (order kept).
            let mut hlumps: Vec<HearthLump> = Vec::with_capacity(members.len());
            for &i in &members {
                let s = slots[i].take().expect("each lump belongs to one component");
                let d_inlet = nearest_inlet(&inlet_vents, &s.centre).max(s.radius_m);
                let velocity_scale = if inlet_vents.is_empty() {
                    1.0
                } else {
                    bed_cross / (4.0 * std::f64::consts::PI * d_inlet * d_inlet)
                };
                hlumps.push(HearthLump {
                    radiation_area_m2: if walls_present {
                        0.0
                    } else {
                        per_lump_open[i] * 2.0 * std::f64::consts::PI * s.radius_m * s.radius_m
                    },
                    velocity_scale,
                    lump: s.lump,
                    radius_m: s.radius_m,
                });
            }
            let __hh=std::time::Instant::now();
            let hearth = Hearth::new(cfg, hlumps, reaction.clone(), emissivity);
            enclosures.push(Enclosure {
                centres: members.iter().map(|&i| centres[i]).collect(),
                hearth,
                ports,
                ambient_k,
                walls: island.take(),
            });
        }
        self.enclosures = enclosures;
        self.enclosures.len()
    }

    /// Steps every enclosure `dt` seconds (the caller states the rate;
    /// 10 Hz intended). Sleeping enclosures cost a bookkeeping check.
    pub fn step(&mut self, dt: f64) -> Vec<EnclosureOutput> {
        assert!(
            dt > 0.0 && dt.is_finite(),
            "an enclosure step needs a duration"
        );
        self.enclosures.iter_mut().map(|e| e.step(dt)).collect()
    }

    /// A registry holding one already-formed enclosure (the
    /// snapshot restore path, `enclosure/state.rs`).
    pub(super) fn single(enclosure: Enclosure) -> Self {
        Self {
            enclosures: vec![enclosure],
        }
    }

    /// The formed enclosures, in formation order.
    pub fn enclosures(&self) -> &[Enclosure] {
        &self.enclosures
    }

    /// Enclosure count.
    pub fn len(&self) -> usize {
        self.enclosures.len()
    }

    /// True when no enclosure formed.
    pub fn is_empty(&self) -> bool {
        self.enclosures.is_empty()
    }
}

/// (total area, Cd-weighted area) of a vent list.
fn vent_totals(vents: &[VentOpening]) -> (f64, f64) {
    vents
        .iter()
        .map(|v| (v.area_m2(), v.area_m2() * v.discharge_coeff))
        .fold((0.0, 0.0), |(a, c), (x, y)| (a + x, c + y))
}

/// Distance from `centre` to the nearest inlet vent centre
/// (infinity when there is none).
fn nearest_inlet(vents: &[VentOpening], centre: &DVec3) -> f64 {
    vents
        .iter()
        .map(|v| centre.distance(v.centre))
        .fold(f64::INFINITY, f64::min)
}
