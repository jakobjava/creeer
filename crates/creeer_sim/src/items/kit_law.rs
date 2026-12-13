//! The material-law facade over [`super::Densities`] (ARCHITECTURE §1.2): one
//! [`MatterLaw`](creeer_materials::MatterLaw) per material id and the pair-friction
//! table, read from pack data only. A terrain rock with no engineering row gets a
//! synthesised law from its geology entry (density, compressive strength, fracture
//! energy, mineral hardness); its moduli stay `None` until the geology data
//! carries them (`docs/future-improvements.md`).

use super::Densities;
use creeer_materials::MatterLaw;
use creeer_terrain::geology::rocks::Strength;

impl Densities {
    /// The engineering row of `material`, if the packs carry one (its thermal
    /// and reaction data included; terrain rocks have no row).
    pub fn material(&self, material: &str) -> Option<&creeer_materials::Material> {
        self.materials.get(material)
    }

    /// The whole engineering table, for facades that resolve a composition
    /// by name (the liquid pool's alloy curve, G3.2 S1/S2).
    pub fn materials(&self) -> &creeer_materials::MaterialTable {
        &self.materials
    }

    /// The material law of `material` (an engineering id or a rock name), if the
    /// packs carry one: a full row's `law` verbatim (one source per field; where
    /// a rock shares the id, the validator holds the two tables' fracture
    /// energies to agree), else a synthesised rock law below.
    pub fn law(&self, material: &str) -> Option<MatterLaw> {
        if let Some(m) = self.materials.get(material) {
            // One source per field, completed where the engineering row
            // is silent: a rock's grain size is its geology entry's
            // (the shipped rock laws state neither consistently).
            let mut law = m.law;
            if law.grain_size.is_none() {
                law.grain_size = self.breaks(material).map(|b| b.grain);
            }
            return Some(law);
        }
        self.rock_law(material)
    }

    /// A solid terrain rock's synthesised law from its measured compressive
    /// strength, fracture energy and mineral hardness, with the pack's stated
    /// ratios (`data/rocklaw.ron`, sources there). Moduli are absent, not
    /// invented; without a rocklaw file there is no synthesised law.
    fn rock_law(&self, material: &str) -> Option<MatterLaw> {
        let ratios = self.rock_law.as_ref()?;
        let id = self.rocks.rock(material)?;
        let rock = &self.rocks.rocks[usize::from(id)];
        let compressive = match rock.strength {
            Strength::Solid { compressive } => compressive,
            Strength::Loose { .. } => return None,
        };
        let breaks = rock.breaks?;
        let hardness = crate::dig::mean_hardness(self.rocks.hardnesses(id));
        let tensile = compressive / ratios.tensile_divisor;
        Some(MatterLaw {
            density: rock.density,
            e_par: None,
            e_perp: None,
            g_par: None,
            f_t_par: tensile,
            f_t_perp: tensile,
            f_c_par: compressive,
            f_c_perp: compressive,
            f_m_par: compressive / ratios.bending_divisor,
            f_v: compressive / ratios.shear_divisor,
            hankinson_n: [2.0; 4],
            g_split: breaks.fracture_energy,
            g_cross: breaks.fracture_energy,
            g_shear: breaks.fracture_energy,
            r_par: breaks.fracture_energy,
            r_perp: breaks.fracture_energy,
            tau_par: compressive / ratios.shear_divisor,
            tau_perp: compressive / ratios.shear_divisor,
            hardness,
            u_saw: ratios.bore_factor * compressive,
            u_bore: ratios.bore_factor * compressive,
            saw_rip_factor: 1.0,
            restitution: ratios.restitution,
            yield_strength: tensile,
            ultimate: tensile,
            elongation: 0.0,
            grain_size: Some(breaks.grain),
            // A rock grows no bark.
            bark_thickness: None,
            bark_separation: None,
        })
    }

    /// Coulomb friction of `a` on `b` (dimensionless): the explicit pair if the
    /// packs state one, else the geometric mean of the self values.
    pub fn friction(&self, a: &str, b: &str) -> Option<f64> {
        self.friction.friction(a, b)
    }

    /// The ground's self friction (soil on soil): what a world's fixed geometry
    /// carries, combined geometrically with each body's own surface value.
    pub fn ground_friction(&self) -> Option<f64> {
        self.friction("soil", "soil")
    }

    /// Soil's rebound for a body's contact with fixed ground (pack rocklaw).
    pub fn ground_restitution(&self) -> Option<f64> {
        self.rock_law.map(|r| r.ground_restitution)
    }

    /// Tags a world's fixed geometry with this pack's ground surface values.
    pub fn apply_ground(&self, world: &mut creeer_physics::world::World) {
        let (friction, restitution) = self.ground_surface();
        world.static_friction = friction;
        world.static_restitution = restitution;
    }

    /// A world's fixed-geometry surface from pack data: (pair friction, rebound),
    /// 0 for either where the packs state none.
    pub fn ground_surface(&self) -> (f64, f64) {
        (
            self.ground_friction().unwrap_or(0.0),
            self.ground_restitution().unwrap_or(0.0),
        )
    }

    /// Tags a freshly built `body` of `material` with its self pair friction and
    /// law restitution (either left at the kernel's 0 where the packs state
    /// neither). The one tagging path for every spawn site.
    pub fn tag(&self, body: &mut creeer_physics::world::Body, material: &str) {
        let (mu, restitution) = self.spawn_surface(material);
        if let Some(mu) = mu {
            body.friction = mu;
        }
        if let Some(restitution) = restitution {
            body.restitution = restitution;
        }
    }

    /// What a freshly built body of `material` carries: its self friction and its
    /// law's restitution, either `None` where the packs state neither.
    pub fn spawn_surface(&self, material: &str) -> (Option<f64>, Option<f64>) {
        (
            self.friction.self_mu(material),
            self.law(material).map(|l| l.restitution),
        )
    }
}
