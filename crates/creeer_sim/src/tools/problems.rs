//! The catalogue's row problems (ADR-0027): every row checked against its
//! model, its stated masses and its one working end, named per row.

use super::{Class, Entry, Recipe, HEAD_MASS_TOLERANCE};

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
