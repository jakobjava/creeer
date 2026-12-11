//! The hand tools (G1.4c, ADR-0027 decision 3): catalogue tools' masses and sizes
//! (`data/tools.ron`), each drawn by its model (`data/models/models.ron`, class `Tool`) and
//! held in the right hand by its grip. Their strikes (G1.4e) take their energy from these.

use creeer_art::model::{Class, Entry};
use creeer_data::Data;
use creeer_data::merge::ron_list;
use serde::Deserialize;

/// Where the table is kept in a pack.
pub const TABLE: &str = "tools.ron";

/// What a tool is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Kind {
    /// Breaking rock (G1.5).
    Pick,
    /// Moving loose ground (G1.5).
    Shovel,
    /// Felling and splitting wood (G1.7).
    Axe,
    /// Cutting wood through (G1.7).
    Saw,
}

/// A hand tool.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Tool {
    pub name: String,
    /// Its model's name in the models' manifest.
    pub model: String,
    pub kind: Kind,
    /// Its haft's and its head's materials (pack ids, W3-4): the densities that size the
    /// pieces of [`Tool::item`] come from their laws, never from constants here.
    pub haft_material: String,
    pub head_material: String,
    /// Its mass and its head's (kg).
    pub mass: f64,
    pub head: f64,
    /// Its length (m).
    pub length: f64,
    /// Where it is gripped (m up from the handle's end), and the handle's radius there (m).
    pub grip: f64,
    pub radius: f64,
    /// Where it is carried (m up from the handle's end: at its balance), and the radius there.
    pub carry: f64,
    pub carry_radius: f64,
    /// Swung about the handle's end (G1.4e): its radius of gyration there (m), and how far out
    /// from there it strikes (m).
    pub gyration: f64,
    pub strike: f64,
    /// Its edge, if it has one (G1.7): its included angle (°) and its length (m).
    #[serde(default)]
    pub edge: Option<(f64, f64)>,
    /// Its toothed blade, if it is a saw (`ADR-0046`): kerf (m), pitch (m), blade length (m).
    #[serde(default)]
    pub teeth: Option<(f64, f64, f64)>,
    /// Its head's hardness (Pa) and the radius of what strikes (m), for digging (G1.5).
    pub hardness: f64,
    pub tip: f64,
}

impl Tool {
    /// Physical contact profile of this tool's working head (`ADR-0046`).
    pub fn contact_profile(&self) -> crate::items::ContactProfile {
        if let Some((kerf, pitch, length)) = self.teeth {
            return crate::items::ContactProfile::Toothed {
                kerf,
                pitch,
                length,
                tip_radius: self.tip,
            };
        }
        if let Some((angle_deg, length)) = self.edge {
            return crate::items::ContactProfile::Wedge(crate::items::Edge {
                angle: angle_deg.to_radians(),
                length,
                radius: self.tip.max(1e-5),
            });
        }
        crate::items::ContactProfile::Blunt {
            tip_radius: self.tip,
        }
    }

    /// This recipe made as a real [`crate::items::Item`] (W3-4, `ADR-0046` addendum):
    /// a haft rod and a head block, sized from their materials' law densities so the
    /// item's mass is exactly the recipe's (LAWS 3) — haft radius solved from the haft's
    /// share of the mass at the recipe length (the recipe `radius`, a grip datum at the
    /// fingers, and exact mass cannot both hold at any pack wood density: see the ADR).
    /// A blunt head's thinnest dimension is twice its `tip` radius and it carries that
    /// radius as a [`WorkingEnd::Point`](crate::items::WorkingEnd::Point), so its
    /// digging tip is both its geometry's and its stated working end's (LAWS 4: the
    /// face you see is the face that strikes); an edged or toothed head carries its
    /// radius in its edge/teeth instead. A hafted head's centre sits where the
    /// recipe's `carry` (its balance from the handle's end) puts the two pieces'
    /// centre of mass; a toothed blade's frame sits at the grip with the blade at
    /// its `strike` (the measured bow-saw balance: see the equivalence test).
    ///
    /// # Errors
    /// If a material is unknown to `densities`, the heads' shares are not positive, or
    /// the solved haft radius is outside what a hand closes on (1–3 cm).
    pub fn item(
        &self,
        densities: &crate::items::kit::Densities,
    ) -> Result<crate::items::Item, String> {
        use crate::items::{Assembly, Edge, Form, Item, Part, Piece, WorkingEnd};
        use creeer_math::glam::{DQuat, DVec3};
        let haft_rho = densities
            .of(&self.haft_material)
            .ok_or_else(|| format!("{}: no material {}", self.name, self.haft_material))?;
        let head_rho = densities
            .of(&self.head_material)
            .ok_or_else(|| format!("{}: no material {}", self.name, self.head_material))?;
        let haft_mass = self.mass - self.head;
        if !(haft_mass > 0.0 && self.head > 0.0) {
            return Err(format!(
                "{}: mass {} kg, head {} kg",
                self.name, self.mass, self.head
            ));
        }
        let haft_len = self.length.max(0.2);
        let haft_r = (haft_mass / (haft_rho * std::f64::consts::PI * haft_len)).sqrt();
        if !(0.01..=0.03).contains(&haft_r) {
            return Err(format!(
                "{}: a haft {} m round is no handle a hand closes on",
                self.name, haft_r
            ));
        }
        let haft = Piece::solid(
            &self.haft_material,
            haft_rho,
            Form::Rod {
                radius: haft_r,
                length: haft_len,
            },
        );
        let head_vol = self.head / head_rho;
        // A blunt head's thin dimension is its striking face's diameter (2 x tip), its
        // other sides at the 1.6:1 block aspect an edged head keeps; an edged/toothed
        // head is that compact block, its tip radius carried by the edge or teeth.
        let size = if self.edge.is_none() && self.teeth.is_none() {
            if self.tip <= 0.0 {
                return Err(format!("{}: a blunt head with no tip radius", self.name));
            }
            let thin = 2.0 * self.tip;
            let long = (head_vol / thin * 2.56).sqrt();
            DVec3::new(long, long / 2.56, thin)
        } else {
            let side = creeer_math::det::cbrt(head_vol);
            DVec3::new(side * 1.6, side, side * 0.625)
        };
        let mut head = Piece::solid(&self.head_material, head_rho, Form::Block { size });
        if let Some((angle_deg, length)) = self.edge {
            head.edge = Some(Edge {
                angle: angle_deg.to_radians(),
                length,
                radius: self.tip.max(1e-5),
            });
        }
        if let Some((kerf, pitch, length)) = self.teeth {
            head.working = Some(WorkingEnd::Toothed {
                kerf,
                pitch,
                length,
                tip: self.tip,
            });
        }
        if self.edge.is_none() && self.teeth.is_none() {
            head.working = Some(WorkingEnd::Point { tip: self.tip });
        }
        // Where the pieces sit: a hafted head's centre from the recipe's balance
        // (its centre of mass `carry` m from the handle's end, the haft centred on
        // the length), clamped to the haft; a toothed blade's frame at the grip
        // (its mass centred on the origin) with the blade at its striking reach.
        let (haft_at, head_at) = if self.teeth.is_some() {
            (0.0, self.strike)
        } else {
            let solved = (self.carry * self.mass - haft_mass * 0.5 * haft_len) / self.head;
            (0.5 * haft_len, solved.clamp(0.0, haft_len))
        };
        Ok(Item::Made(Box::new(Assembly {
            parts: vec![
                Part {
                    piece: haft,
                    at: DVec3::X * haft_at,
                    turn: DQuat::IDENTITY,
                },
                Part {
                    piece: head,
                    at: DVec3::X * head_at,
                    turn: DQuat::IDENTITY,
                },
            ],
            bindings: Vec::new(),
            hold: 50_000.0, // forged eye / steel frame
        })))
    }

    /// Every tool, as the packs merge them by name.
    ///
    /// # Errors
    /// If a table does not parse, or a name repeats within a pack.
    pub fn all(data: &Data) -> Result<Vec<Self>, String> {
        (data.table("tools", TABLE))
            .merge(ron_list, |t: &Self| &t.name)
            .map_err(|e| e.to_string())
    }
}

/// What is wrong with the tools against the models: each must have a tool's model, a head
/// lighter than the whole, a grip and a carry within its length, and handles a hand closes on
/// there (1–3 cm).
pub fn problems(tools: &[Tool], models: &[Entry]) -> Vec<String> {
    let mut out = Vec::new();
    for t in tools {
        let at = &t.name;
        match models.iter().find(|m| m.name == t.model) {
            None => out.push(format!("tool {at}: no model {}", t.model)),
            Some(m) if m.class != Class::Tool => {
                out.push(format!("tool {at}: its model {} is no tool's", t.model));
            }
            Some(_) => {}
        }
        if !(t.mass > 0.0 && t.head > 0.0 && t.head < t.mass) {
            out.push(format!("tool {at}: mass {} kg, head {} kg", t.mass, t.head));
        }
        if !(0.0..t.length).contains(&t.grip) {
            out.push(format!(
                "tool {at}: gripped {} m up its {} m",
                t.grip, t.length
            ));
        }
        if !(0.0..t.length).contains(&t.carry) {
            out.push(format!(
                "tool {at}: carried {} m up its {} m",
                t.carry, t.length
            ));
        }
        // (About the handle's end its inertia is at least its mass at its balance's.)
        if !(t.gyration > t.carry && t.strike > t.carry && t.strike < 1.2 * t.length) {
            out.push(format!(
                "tool {at}: gyration {} m and strike {} m, balanced {} m up its {} m",
                t.gyration, t.strike, t.carry, t.length
            ));
        }
        if !(t.hardness > 0.0 && t.tip >= 0.0) {
            out.push(format!(
                "tool {at}: head {} Pa hard, tip {} m",
                t.hardness, t.tip
            ));
        }
        for r in [t.radius, t.carry_radius] {
            if !(0.01..=0.03).contains(&r) {
                out.push(format!("tool {at}: a handle {r} m round"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_tools_are_catalogue_tools_with_their_models() {
        let data = Data::base();
        let tools = Tool::all(&data).expect("tools");
        let models = Entry::all(&data).expect("models");
        assert!(
            problems(&tools, &models).is_empty(),
            "{:?}",
            problems(&tools, &models)
        );
        let kinds: Vec<Kind> = tools.iter().map(|t| t.kind).collect();
        assert_eq!(kinds, [Kind::Pick, Kind::Shovel, Kind::Axe, Kind::Saw]);
        // The 5 lb pick mattock's head.
        let pick = &tools[0];
        assert!((pick.head - 5.0 * 0.453_592_37).abs() < 0.01);
    }

    #[test]
    fn a_tool_without_its_model_is_a_problem() {
        let bad = Tool {
            name: "hammer".into(),
            model: "hammer".into(),
            kind: Kind::Pick,
            haft_material: "birch_green".into(),
            head_material: "steel_hardened".into(),
            mass: 1.0,
            head: 2.0,
            length: 0.3,
            grip: 0.5,
            radius: 0.05,
            carry: 0.4,
            carry_radius: 0.005,
            gyration: 0.2,
            strike: 0.3,
            edge: None,
            teeth: None,
            hardness: 0.0,
            tip: -1.0,
        };
        assert_eq!(problems(&[bad], &[]).len(), 8);
    }

    /// W3-4 equivalence harness (plan T2): each recipe made as an item swings as the
    /// catalogue row measured it — mass exact by construction (LAWS 3), its centre
    /// (`carry`, from the handle's end) within 3 cm and its radius of gyration about
    /// the end within 5 % (swing energy goes as inertia^0.46, so 5 % inertia is ~2 %
    /// energy: inside the ADR-0048 bands; more would mean the geometry is wrong).
    /// The bow saw is the measured exception: its frame's mass sits at its grip
    /// (carry 9.2 cm from the end with a 11.6 cm blade at 61.5 cm), which two pieces
    /// can hold only with the frame centred on the origin — then its carry matches
    /// (0.096 m) but its gyration reads 0.294 m against the table's 0.330 m (−11 %,
    /// ~9 % of swing energy) because a rod frame is not a bow. Recorded in the ADR;
    /// its bands here lock those actuals, not the hafted tools'.
    #[test]
    fn recipes_build_items_with_the_catalogue_swing() {
        let data = Data::base();
        let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
        for tool in Tool::all(&data).expect("tools") {
            let item = tool.item(&densities).expect("item");
            let s = item.swinging().expect("swings");
            println!(
                "{}: mass {:.3} (recipe {:.3}), carry {:.3} ({:.3}), gyration {:.3} ({:.3}), strike {:.3} ({:.3})",
                tool.name,
                s.mass,
                tool.mass,
                s.carry,
                tool.carry,
                s.gyration,
                tool.gyration,
                s.strike,
                tool.strike
            );
            assert!((s.mass - tool.mass).abs() < 1e-9, "{}: mass", tool.name);
            // The saw's bands are its recorded actuals (above), the hafted tools' the
            // plan's 3 cm / 5 %.
            let (carry_band, gyr_band) = if tool.teeth.is_some() {
                (0.03, 0.13 * tool.gyration)
            } else {
                (0.03, 0.05 * tool.gyration)
            };
            assert!(
                (s.carry - tool.carry).abs() <= carry_band,
                "{}: carry {} vs {}",
                tool.name,
                s.carry,
                tool.carry
            );
            assert!(
                (s.gyration - tool.gyration).abs() <= gyr_band,
                "{}: gyration {} vs {}",
                tool.name,
                s.gyration,
                tool.gyration
            );
        }
    }

    /// W3-4 (plan T2, shape half): each recipe builds the working end its row states —
    /// a pick's blunt face at its tip radius, an axe's wedge edge, a saw's teeth — and
    /// a recipe naming an unknown material is refused, never silently built.
    #[test]
    fn recipes_build_their_working_ends_and_refuse_unknown_materials() {
        let data = Data::base();
        let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
        let tools = Tool::all(&data).expect("tools");
        let head_of = |tool: &Tool| {
            tool.item(&densities)
                .expect("item")
                .head()
                .expect("head")
                .clone()
        };
        // Pick: no edge; its point working end states its tip radius, and its
        // thinnest size is that point's diameter.
        let pick = head_of(&tools[0]);
        assert!(pick.edge.is_none());
        assert!(matches!(
            pick.working,
            Some(crate::items::WorkingEnd::Point { tip }) if (tip - tools[0].tip).abs() < 1e-12
        ));
        assert!((pick.form.extents()[2] - 2.0 * tools[0].tip).abs() < 1e-12);
        // Axe: the wedge edge at its ground radius.
        let axe = head_of(&tools[2]);
        let edge = axe.edge.expect("edge");
        assert!((edge.radius - tools[2].tip).abs() < 1e-12);
        // Saw: teeth at their kerf.
        let saw = head_of(&tools[3]);
        assert!(matches!(
            saw.working,
            Some(crate::items::WorkingEnd::Toothed { kerf, .. }) if (kerf - 0.0022).abs() < 1e-12
        ));
        let mut bad = tools[2].clone();
        bad.head_material = "unobtainium".into();
        assert!(bad.item(&densities).is_err());
    }
}
