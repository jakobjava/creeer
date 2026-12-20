//! Hand-tool spawn recipes (G1.4c, ADR-0027 decision 3; W3-4): each row of
//! `data/tools.ron` is a real tool's measured mass, sizes and swing (`carry`,
//! `gyration`, `strike` about the handle's end, as modelled in G1.4c), from which
//! [`Recipe::item`] makes the same `Item::Made` a player binds by hand. The measured
//! numbers stay as the recipe's validation datum; nothing runtime reads them —
//! a spawned tool swings by its pieces, like any made one.

use creeer_art::model::{Class, Entry};
use creeer_data::Data;
use creeer_data::merge::ron_list;
use pair_legs::pair_legs_item;
use serde::Deserialize;

mod pair_legs;

/// Where the table is kept in a pack.
pub const TABLE: &str = "tools.ron";

/// How far a recipe's head mass may stray from its head block's
/// density-times-volume before [`problems`] refuses it (a dimensionless
/// share). The shipped rows state blocks transcribed exactly from the
/// blocks the code used to build, so they sit at zero; the 5 % admits a
/// block that stands for a real head (eye hole, taper and teeth taken out
/// of a rectangular block), the same order as the 5 % gyration band the
/// catalogue swing test already accepts between built item and datum.
pub const HEAD_MASS_TOLERANCE: f64 = 0.05;

/// The kit pieces a row's creative key hands as a player-made tool, by
/// name: haft, head, binding (row data, LAWS 7 — no tool name in code).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct KitMade {
    pub haft: String,
    pub head: String,
    pub binding: String,
}

/// One hand tool as a spawn recipe (W3-4).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Recipe {
    pub name: String,
    /// Its model's name in the models' manifest.
    pub model: String,
    /// Its haft's and its head's materials (pack ids, W3-4): the densities that size the
    /// pieces of [`Recipe::item`] come from their laws, never from constants here.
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
    /// Its rotary bore bit, if it bores: bore radius (m) and helical pitch
    /// (m per turn, a lead screw's feed). Edge, teeth and auger are mutually
    /// exclusive (checked in [`problems`]); all absent is a blunt head.
    #[serde(default)]
    pub auger: Option<(f64, f64)>,
    /// The face-mark style its point lays (`crate::solid::marks`
    /// constants), if this row's point is a marker (a scribe/awl): the
    /// blunt head then carries it as its `WorkingEnd::Point` datum.
    /// Absent (every shipped row before the marker rows): no marks.
    #[serde(default)]
    pub mark: Option<u8>,
    /// A two-legged marking tool (dividers, research §4 step 5): its legs'
    /// length and radius (m). For such a row the haft material is the legs'
    /// (two steel rods, each carrying a prick point) and the head material
    /// and block are the hinge they turn on; `mass − head` is the legs'
    /// mass. Absent on every single-head row.
    #[serde(default)]
    pub legs: Option<(f64, f64)>,
    /// Its parts as the kit's pieces by name (haft, head, binding), assembled
    /// through the one `bind_split` path a hand binding takes — a creative
    /// key that hands the tool as a player makes it (row data; no tool is
    /// named in code). Absent: the row's blocks build the tool.
    #[serde(default)]
    pub kit_made: Option<KitMade>,
    /// The radius of what strikes (m), for digging (G1.5) and its edge: a forged
    /// pick's point 3 mm, a shovel's blade 1 mm, a ground axe edge 10 µm, a saw's
    /// teeth 0.5 mm. Its head's hardness is its material law's, never this row's.
    pub tip: f64,
    /// The most force the joint between haft and head holds before the head
    /// works loose (N): its eye's or frame's shear capacity against its head
    /// material, stated per tool in the pack (row 40). The shipped rows
    /// carry 50_000 N, the constant the code held before this field; pack
    /// authors stating a different eye or head state their own.
    pub hold_n: f64,
    /// Its head block's length, width and thickness (m): the block
    /// [`Recipe::item`] spawns, on the blunt and edged paths alike. Its
    /// mass is its head material's density times this volume, checked
    /// against `head` in [`problems`] within [`HEAD_MASS_TOLERANCE`].
    pub head_dims: (f64, f64, f64),
}

impl Recipe {
    /// This recipe made as a real [`crate::items::Item`] (W3-4, `ADR-0046` addendum):
    /// a haft rod and a head block, sized from their materials' law densities so the
    /// item's mass is exactly the recipe's (LAWS 3) — haft radius solved from the haft's
    /// share of the mass at the recipe length (the recipe `radius`, a grip datum at the
    /// fingers, and exact mass cannot both hold at any pack wood density: see the ADR).
    /// Its head block is the row's `head_dims` on the blunt and the edged paths alike
    /// (row 40: no aspect is invented in code); a blunt head also carries its `tip`
    /// radius as a [`WorkingEnd::Point`](crate::items::WorkingEnd::Point), so its
    /// digging tip is the working end its row states (LAWS 4: the face you see is the
    /// face that strikes; in the shipped rows a blunt block's thinnest side is twice
    /// its `tip`, by the data, not by this function); an edged, toothed or bored
    /// head carries its working radius in its edge/teeth/bit instead. A hafted head's centre sits where the
    /// recipe's `carry` (its balance from the handle's end) puts the two pieces'
    /// centre of mass; a toothed blade's frame sits at the grip with the blade at
    /// its `strike` (the measured bow-saw balance: see the equivalence test).
    ///
    /// # Errors
    /// If a material is unknown to `densities`, the heads' shares are not positive,
    /// `hold_n` or a head side is not positive, or the solved haft radius is outside
    /// what a hand closes on (1–3 cm).
    pub fn item(
        &self,
        densities: &crate::items::kit::Densities,
    ) -> Result<crate::items::Item, String> {
        use crate::items::{Assembly, Edge, Form, Item, Part, Piece, WorkingEnd};
        use creeer_math::glam::{DQuat, DVec3};
        // Every row, on either build path: a non-positive `hold_n` or head
        // side is a named row error, checked before the paths diverge.
        if !(self.hold_n > 0.0 && self.hold_n.is_finite()) {
            return Err(format!(
                "{}: hold_n {} N holds nothing",
                self.name, self.hold_n
            ));
        }
        if [self.head_dims.0, self.head_dims.1, self.head_dims.2]
            .iter()
            .any(|&s| !(s > 0.0 && s.is_finite()))
        {
            return Err(format!(
                "{}: head_dims {:?} m is no block",
                self.name, self.head_dims
            ));
        }
        // A two-legged row builds its own assembly (`pair_legs_item`).
        if let Some((leg_len, leg_r)) = self.legs {
            return pair_legs_item(self, densities, leg_len, leg_r);
        }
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
        // The head block is the row's own; a blunt head needs a tip radius.
        if self.edge.is_none() && self.teeth.is_none() && self.auger.is_none() && self.tip <= 0.0 {
            return Err(format!("{}: a blunt head with no tip radius", self.name));
        }
        let size = DVec3::new(self.head_dims.0, self.head_dims.1, self.head_dims.2);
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
        if let Some((radius, pitch)) = self.auger {
            head.working = Some(WorkingEnd::Auger { radius, pitch });
        }
        if self.edge.is_none() && self.teeth.is_none() && self.auger.is_none() {
            head.working = Some(WorkingEnd::Point {
                tip: self.tip,
                mark: self.mark,
            });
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
            hold: self.hold_n,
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

/// What is wrong with the recipes against the models and materials: each must have
/// a tool's model, a head lighter than the whole, a grip and a carry within its
/// length, handles a hand closes on there (1–3 cm), a positive `hold_n` and head
/// block, materials the packs know, and a build ([`Recipe::item`]) a hand can
/// hold — where `densities` are given, its head block's implied mass
/// (density × `head_dims` volume) within [`HEAD_MASS_TOLERANCE`] of `head`.
pub fn problems(
    tools: &[Recipe],
    models: &[Entry],
    densities: Option<&crate::items::kit::Densities>,
) -> Vec<String> {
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
        if t.tip < 0.0 {
            out.push(format!("tool {at}: tip {} m", t.tip));
        }
        if !(t.hold_n > 0.0 && t.hold_n.is_finite()) {
            out.push(format!("tool {at}: hold_n {} N", t.hold_n));
        }
        if [t.head_dims.0, t.head_dims.1, t.head_dims.2]
            .iter()
            .any(|&s| !(s > 0.0 && s.is_finite()))
        {
            out.push(format!(
                "tool {at}: head_dims ({}, {}, {}) m",
                t.head_dims.0, t.head_dims.1, t.head_dims.2
            ));
        }
        // One working end per head: an edge, teeth or a bore bit, never two.
        let ends = [t.edge.is_some(), t.teeth.is_some(), t.auger.is_some()]
            .iter()
            .filter(|b| **b)
            .count();
        if ends > 1 {
            out.push(format!("tool {at}: edge, teeth and auger stated together"));
        }
        if let Some((radius, pitch)) = t.auger
            && !(radius > 0.0 && pitch > 0.0)
        {
            out.push(format!(
                "tool {at}: auger radius {radius} m, pitch {pitch} m"
            ));
        }
        // A mark style belongs on a plain point head only, and must name
        // a style the sim defines (checked in problems, refused in item
        // by the point it builds — an edged/toothed/bored head stated
        // with one is a row error, never a silent marker).
        if let Some(style) = t.mark
            && (style > crate::solid::marks::MARK_CHALK
                || t.edge.is_some()
                || t.teeth.is_some()
                || t.auger.is_some())
        {
            out.push(format!(
                "tool {at}: mark style {style} on a head that is no plain point"
            ));
        }
        // A legs row carries its prick datum on its legs (built in
        // `pair_legs_item`), never a row mark or another working end, and
        // its legs must be sane metre sizes.
        if let Some((leg_len, leg_r)) = t.legs
            && (!(leg_len > 0.0 && leg_r > 0.0 && leg_len.is_finite() && leg_r.is_finite())
                || t.mark.is_some()
                || t.edge.is_some()
                || t.teeth.is_some()
                || t.auger.is_some())
        {
            out.push(format!(
                "tool {at}: legs ({leg_len}, {leg_r}) m with a single-head working end"
            ));
        }
        if let Some(d) = densities {
            if d.of(&t.haft_material).is_none() || d.of(&t.head_material).is_none() {
                let missing = if d.of(&t.haft_material).is_none() {
                    &t.haft_material
                } else {
                    &t.head_material
                };
                out.push(format!("tool {at}: no material {missing}"));
            } else {
                // The W3-4 validation datum: the row's stated head mass
                // against what its stated block weighs at its material's
                // density, within the stated tolerance.
                let rho = d.of(&t.head_material).expect("checked above");
                let implied = rho * t.head_dims.0 * t.head_dims.1 * t.head_dims.2;
                if t.head > 0.0
                    && [t.head_dims.0, t.head_dims.1, t.head_dims.2]
                        .iter()
                        .all(|&s| s > 0.0 && s.is_finite())
                    && (implied - t.head).abs() > HEAD_MASS_TOLERANCE * t.head
                {
                    out.push(format!(
                        "tool {at}: head_dims imply {implied:.3} kg, its head is {} kg",
                        t.head
                    ));
                }
                // A legs row's haft share is its two legs at the legs'
                // density, by the same tolerance as the head block.
                if let Some((leg_len, leg_r)) = t.legs
                    && let Some(rho_leg) = d.of(&t.haft_material)
                {
                    let legs_mass = 2.0 * std::f64::consts::PI * leg_r * leg_r * leg_len * rho_leg;
                    let stated = t.mass - t.head;
                    if stated > 0.0 && (legs_mass - stated).abs() > HEAD_MASS_TOLERANCE * stated {
                        out.push(format!(
                            "tool {at}: its legs imply {legs_mass:.3} kg, mass-head is {stated} kg"
                        ));
                    }
                }
                if let Err(why) = t.item(d) {
                    out.push(format!("tool {at}: {why}"));
                }
            }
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
#[path = "tools_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tools_hold_tests.rs"]
mod hold_tests;
