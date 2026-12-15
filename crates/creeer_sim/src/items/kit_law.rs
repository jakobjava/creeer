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
            hankinson_n: ratios.hankinson_n,
            g_split: breaks.fracture_energy,
            g_cross: breaks.fracture_energy * ratios.g_cross_ratio,
            g_shear: breaks.fracture_energy * ratios.g_shear_ratio,
            r_par: breaks.fracture_energy * ratios.separation_ratio,
            r_perp: breaks.fracture_energy * ratios.separation_ratio,
            tau_par: compressive / ratios.shear_divisor,
            tau_perp: compressive / ratios.shear_divisor,
            hardness,
            u_saw: ratios.bore_factor * compressive,
            u_bore: ratios.bore_factor * compressive,
            saw_rip_factor: ratios.saw_rip_factor,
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

    /// Tags a world's fixed geometry with this pack's ground surface values: the
    /// soil pair's friction, the rocklaw rebound, and the soil row's own surface
    /// elasticity (`surface_modulus`/`surface_poisson`, T05a) — the one static
    /// surface every ground contact in the world carries until per-point ground
    /// surfaces land. A pack with no soil row leaves the world's surface as built
    /// (the physics kernel's interim default, removed by T05c).
    pub fn apply_ground(&self, world: &mut creeer_physics::world::World) {
        let (friction, restitution, surface) = self.ground_surface();
        world.static_friction = friction;
        world.static_restitution = restitution;
        if let Some(surface) = surface {
            world.static_surface = surface;
        }
    }

    /// A world's fixed-geometry surface from pack data: (pair friction, rebound,
    /// the soil row's surface), friction/rebound 0 where the packs state none and
    /// the surface `None` where they state no soil.
    pub fn ground_surface(&self) -> (f64, f64, Option<creeer_physics::world::surface::Surface>) {
        (
            self.ground_friction().unwrap_or(0.0),
            self.ground_restitution().unwrap_or(0.0),
            self.rock_surface("soil"),
        )
    }

    /// A rock's own contact surface from its geology row (T05a): its stated
    /// surface modulus (Pa) and Poisson's ratio, `None` where `material` is no rock.
    pub fn rock_surface(&self, material: &str) -> Option<creeer_physics::world::surface::Surface> {
        let rock = &self.rocks.rocks[usize::from(self.rocks.rock(material)?)];
        Some(creeer_physics::world::surface::Surface::new(
            rock.surface_modulus,
            rock.surface_poisson,
        ))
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

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_data::Data;
    use std::path::{Path, PathBuf};

    fn repo_path(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }

    /// T05a (audit row 29): the stamped ground surface follows the pack's ground
    /// (soil) row — the shipped pack stamps its migrated 20 MPa/0.30, and the
    /// invented pack, which restates soil at 7 MPa/0.41, stamps those instead.
    /// Both directions, through `apply_ground` onto a real world.
    #[test]
    fn ground_surface_follows_the_packs_ground_row() {
        let shipped = Densities::from_data(&Data::base()).unwrap();
        let (_, _, surface) = shipped.ground_surface();
        let surface = surface.expect("the shipped pack states soil's surface");
        assert!((surface.youngs_modulus - 20.0e6).abs() < 1.0);
        assert!((surface.poisson_ratio - 0.30).abs() < 1e-12);
        let mut world = creeer_physics::world::World::new(0.01);
        shipped.apply_ground(&mut world);
        assert_eq!(world.static_surface, surface);

        let data = Data::open(&repo_path("data"), &[repo_path("tests/packs/law2")]).unwrap();
        let invented = Densities::from_data(&data).unwrap();
        let (_, _, invented_surface) = invented.ground_surface();
        let invented_surface = invented_surface.expect("the invented pack states soil's surface");
        assert!((invented_surface.youngs_modulus - 7.0e6).abs() < 1.0);
        assert!((invented_surface.poisson_ratio - 0.41).abs() < 1e-12);
        let mut invented_world = creeer_physics::world::World::new(0.01);
        invented.apply_ground(&mut invented_world);
        assert_eq!(invented_world.static_surface, invented_surface);
        assert_ne!(invented_world.static_surface, world.static_surface);

        // A rock's own surface reads its row: the invented stone states 41 GPa/0.27.
        let stone = invented.rock_surface("invented stone").unwrap();
        assert!((stone.youngs_modulus - 41.0e9).abs() < 1.0);
        assert!((stone.poisson_ratio - 0.27).abs() < 1e-12);
    }

    /// Shipped-pack parity (T05a): every loose rock with a `data/sound/grounds.ron`
    /// row stamps that file's migrated modulus (geology/rocks.ron is now their
    /// source; see ADR-00XX), each with a Poisson's ratio in (0, 0.5).
    #[test]
    fn shipped_ground_rocks_carry_the_migrated_sound_moduli() {
        let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&Data::base()).unwrap();
        for (name, modulus) in [
            ("soil", 20.0e6),
            ("mud", 5.0e6),
            ("gravel", 150.0e6),
            ("gold placer gravel", 150.0e6),
            ("regolith", 30.0e6),
        ] {
            let rock = &rocks.rocks[usize::from(rocks.rock(name).unwrap())];
            assert!((rock.surface_modulus - modulus).abs() < 1.0, "{name}");
            assert!(
                rock.surface_poisson > 0.0 && rock.surface_poisson < 0.5,
                "{name}: {}",
                rock.surface_poisson
            );
        }
    }

    /// T06 shipped-identity probe: the four green woods' stated `across` values
    /// (1.8/1.8/1.9/3.4 MPa, the deleted duplicate field) are their laws'
    /// `f_c_perp`, and C24's law states 2.5 MPa; `Densities::across` and every
    /// shipped species resolve that same law number.
    #[test]
    fn shipped_across_grain_strength_is_the_laws_number() {
        let densities = Densities::from_data(&Data::base()).unwrap();
        for (id, want) in [
            ("spruce_green", 1.8e6),
            ("pine_green", 1.8e6),
            ("birch_green", 1.9e6),
            ("oak_green", 3.4e6),
            ("spruce_c24", 2.5e6),
        ] {
            let law = densities.law(id).unwrap();
            assert!(
                (law.f_c_perp - want).abs() < 1.0,
                "{id}: {} != {want}",
                law.f_c_perp
            );
            assert_eq!(densities.across(id), Some(law.f_c_perp), "{id}");
        }
        // Round 1: woods-only — rocks and non-woods keep no wedged split hold.
        assert_eq!(densities.across("basalt"), None);
        assert_eq!(densities.across("steel_s235"), None);
        assert_eq!(densities.across("granite"), None);
        let species = crate::trees::species::load(&Data::base()).unwrap();
        for s in &species {
            assert_eq!(
                s.across,
                densities.law(&s.wood).unwrap().f_c_perp,
                "{}",
                s.name
            );
        }
    }

    /// T06 shipped rock synthesis: basalt (no engineering row) synthesises
    /// today's numbers — Hankinson 2s, every fracture/separation energy its
    /// measured fracture energy, saw rip factor 1.
    #[test]
    fn shipped_rock_synthesis_keeps_todays_numbers() {
        let data = Data::base();
        let densities = Densities::from_data(&data).unwrap();
        let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&data).unwrap();
        let basalt = &rocks.rocks[usize::from(rocks.rock("basalt").unwrap())];
        let fe = basalt.breaks.unwrap().fracture_energy;
        let law = densities.law("basalt").unwrap();
        assert_eq!(law.hankinson_n, [2.0; 4]);
        assert_eq!(
            (law.g_split, law.g_cross, law.g_shear, law.r_par, law.r_perp),
            (fe, fe, fe, fe, fe)
        );
        assert_eq!(law.saw_rip_factor, 1.0);
    }

    /// A one-pack mod (in `target/agent-tmp`) whose `rocklaw.ron` is `text`,
    /// opened on the base pack, as `content_tests::broken` builds its packs.
    fn rocklaw_data(name: &str, text: &str) -> Data {
        let root = repo_path(&format!(
            "target/agent-tmp/rocklaw-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let pack = root.join("altrocklaw");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(
            pack.join("pack.ron"),
            "Pack(name: \"altrocklaw\", version: \"1\", requires: [\"base\"])",
        )
        .unwrap();
        std::fs::write(pack.join("rocklaw.ron"), text).unwrap();
        Data::open(&repo_path("data"), std::slice::from_ref(&root)).unwrap()
    }

    fn rocklaw_text(hankinson: &str, g_cross: &str, g_shear: &str, sep: &str, saw: &str) -> String {
        format!(
            "(tensile_divisor: 12.0, bending_divisor: 8.0, shear_divisor: 10.0, \
             bore_factor: 8.3, restitution: 0.3, ground_restitution: 0.1, \
             hankinson_n: {hankinson}, g_cross_ratio: {g_cross}, \
             g_shear_ratio: {g_shear}, separation_ratio: {sep}, \
             saw_rip_factor: {saw}, sources: \"synthetic test rocklaw\")"
        )
    }

    /// T06: a pack stating different rocklaw ratios synthesises exactly those
    /// (Hankinson, fracture/separation ratios x fracture energy, saw rip).
    #[test]
    fn synthesised_rock_law_comes_from_the_pack_rocklaw() {
        let text = rocklaw_text("(3.0, 2.5, 2.0, 1.5)", "0.5", "1.5", "2.0", "0.8");
        let data = rocklaw_data("altvals", &text);
        let densities = Densities::from_data(&data).unwrap();
        let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&data).unwrap();
        let basalt = &rocks.rocks[usize::from(rocks.rock("basalt").unwrap())];
        let fe = basalt.breaks.unwrap().fracture_energy;
        let law = densities.law("basalt").unwrap();
        assert_eq!(law.hankinson_n, [3.0, 2.5, 2.0, 1.5]);
        assert_eq!(law.g_split, fe);
        assert_eq!(law.g_cross, 0.5 * fe);
        assert_eq!(law.g_shear, 1.5 * fe);
        assert_eq!((law.r_par, law.r_perp), (2.0 * fe, 2.0 * fe));
        assert_eq!(law.saw_rip_factor, 0.8);
    }

    /// T06 range checks: out-of-range rocklaw values are refused at load
    /// naming the field (mirroring the law and divisor checks).
    #[test]
    fn rocklaw_out_of_range_is_refused_naming_the_field() {
        for (tag, text, field) in [
            (
                "hank",
                rocklaw_text("(3.5, 2.0, 2.0, 2.0)", "1.0", "1.0", "1.0", "1.0"),
                "hankinson_n",
            ),
            (
                "gcross",
                rocklaw_text("(2.0, 2.0, 2.0, 2.0)", "0.0", "1.0", "1.0", "1.0"),
                "g_cross_ratio",
            ),
            (
                "gshear",
                rocklaw_text("(2.0, 2.0, 2.0, 2.0)", "1.0", "-1.0", "1.0", "1.0"),
                "g_shear_ratio",
            ),
            (
                "sep",
                rocklaw_text("(2.0, 2.0, 2.0, 2.0)", "1.0", "1.0", "0.0", "1.0"),
                "separation_ratio",
            ),
            (
                "saw",
                rocklaw_text("(2.0, 2.0, 2.0, 2.0)", "1.0", "1.0", "1.0", "1.5"),
                "saw_rip_factor",
            ),
        ] {
            let data = rocklaw_data(tag, &text);
            let err = creeer_materials::RockLaw::from_data(&data)
                .expect_err("an out-of-range rocklaw is refused");
            assert!(
                err.contains(field) && err.contains("outside"),
                "{field}: {err}"
            );
        }
    }

    /// T06: a pack row still stating the deleted `across:` field is refused
    /// at load (deny-unknown-fields) naming `across`, not silently read.
    #[test]
    fn a_stray_across_field_is_refused_by_name() {
        let shipped = std::fs::read_to_string(repo_path("data/materials/engineering.ron")).unwrap();
        let stray = shipped.replace(
            "id: \"spruce_c24\",",
            "id: \"spruce_c24\",\n        across: Some(\"9 MPa\"),",
        );
        assert_ne!(stray, shipped);
        let err = creeer_materials::MaterialTable::parse(&stray)
            .expect_err("a stray across: field is refused");
        assert!(err.contains("across"), "{err}");
    }
}
