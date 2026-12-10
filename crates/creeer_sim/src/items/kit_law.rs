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
    /// The material law of `material` (an engineering id or a rock name), if the
    /// packs carry one: a full row's `law`, with a same-named rock's fracture
    /// energy and grain overlaid where the rock table also knows it.
    pub fn law(&self, material: &str) -> Option<MatterLaw> {
        if let Some(m) = self.materials.get(material) {
            let mut law = m.law;
            if let Some(b) = self.breaks(material) {
                law.g_split = b.fracture_energy;
                law.g_cross = b.fracture_energy;
                law.g_shear = b.fracture_energy;
                law.grain_size = Some(b.grain);
            }
            return Some(law);
        }
        self.rock_law(material)
    }

    /// A solid terrain rock's synthesised law. Derived strength ratios are flagged
    /// estimates (a rock's tensile strength runs UCS/8 to UCS/20, mid ~UCS/12):
    /// only the compressive strength, fracture energies and hardness are measured
    /// data here; moduli are absent, not invented.
    fn rock_law(&self, material: &str) -> Option<MatterLaw> {
        let id = self.rocks.rock(material)?;
        let rock = &self.rocks.rocks[usize::from(id)];
        let compressive = match rock.strength {
            Strength::Solid { compressive } => compressive,
            Strength::Loose { .. } => return None,
        };
        let breaks = rock.breaks?;
        let hardness = crate::dig::mean_hardness(self.rocks.hardnesses(id));
        Some(MatterLaw {
            density: rock.density,
            e_par: None,
            e_perp: None,
            g_par: None,
            f_t_par: compressive / 12.0,
            f_t_perp: compressive / 12.0,
            f_c_par: compressive,
            f_c_perp: compressive,
            f_m_par: compressive / 8.0,
            f_v: compressive / 10.0,
            hankinson_n: [2.0; 4],
            g_split: breaks.fracture_energy,
            g_cross: breaks.fracture_energy,
            g_shear: breaks.fracture_energy,
            r_par: breaks.fracture_energy,
            r_perp: breaks.fracture_energy,
            tau_par: compressive / 10.0,
            tau_perp: compressive / 10.0,
            hardness,
            // Boring at ADR-0048's 8.3 x strength ratio, carried to stone (nominal;
            // sawing a grainless solid never reaches the saw branch).
            u_saw: 8.3 * compressive,
            u_bore: 8.3 * compressive,
            saw_rip_factor: 1.0,
            restitution: 0.3,
            yield_strength: compressive / 12.0,
            ultimate: compressive / 12.0,
            elongation: 0.0,
            grain_size: Some(breaks.grain),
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
