//! The materials-adjacent half of the data validator (LAWS law 2): friction
//! pair ids known and a self pair per material; a rock shared by both tables
//! carrying one fracture energy; and rock-law ratios present where rock-only
//! solids need synthesising. Law ranges and process zones are checked with the
//! materials themselves, in `MaterialTable`.

use creeer_data::Data;
use creeer_materials::{FrictionTable, MaterialTable, RockLaw};
use creeer_terrain::geology::rocks::RockTable;

/// `(pair count, errors)` for `data`'s merged friction table against its materials.
pub(super) fn check(data: &Data, rocks: &RockTable) -> (usize, Vec<String>) {
    let f = match FrictionTable::from_data(data) {
        Ok(f) => f,
        Err(e) => return (0, vec![e]),
    };
    let count = f.pairs().count();
    let mats = match MaterialTable::from_data(data) {
        Ok(m) => m,
        // Pair checks against an unloaded table would be vacuous: say so.
        Err(e) => {
            return (
                count,
                vec![format!("friction pairs unchecked: materials: {e}")],
            );
        }
    };
    let mut errors = Vec::new();
    for (a, b, _) in f.pairs() {
        for id in [a, b] {
            if mats.get(id).is_none() && rocks.rock(id).is_none() {
                errors.push(format!("friction: unknown material {id:?}"));
            }
        }
    }
    let ids: Vec<&str> = mats
        .all()
        .iter()
        .map(|m| m.id.as_str())
        .chain(rocks.rocks.iter().map(|r| r.name.as_str()))
        .collect();
    for id in ids.iter().copied() {
        if f.self_mu(id).is_none() {
            errors.push(format!("friction: {id:?} has no self pair"));
        }
    }
    // One fracture energy per shared id: the engineering law and the rock's
    // Breaks must agree (no runtime overlay picks one silently).
    for m in mats.all() {
        let Some(rock_id) = rocks.rock(&m.id) else {
            continue;
        };
        let Some(breaks) = rocks.rocks[usize::from(rock_id)].breaks else {
            continue;
        };
        if (m.law.g_split - breaks.fracture_energy).abs() > 0.0 {
            errors.push(format!(
                "material {}: law fracture energy {} disagrees with its rock's {}",
                m.id, m.law.g_split, breaks.fracture_energy
            ));
        }
    }
    // Rock-only solids synthesise their law from the rocklaw ratios: required
    // wherever such a rock exists, absent only where none does.
    match RockLaw::from_data(data) {
        Ok(Some(_)) => {}
        Ok(None) => {
            let needs = rocks.rocks.iter().any(|r| {
                r.breaks.is_some()
                    && matches!(
                        r.strength,
                        creeer_terrain::geology::rocks::Strength::Solid { .. }
                    )
                    && mats.get(&r.name).is_none()
            });
            if needs {
                errors.push("rocklaw: missing (rock-only solids need synthesis ratios)".into());
            }
        }
        Err(e) => errors.push(e),
    }
    (count, errors)
}
