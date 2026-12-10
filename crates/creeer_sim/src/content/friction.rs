//! The friction-pair half of the data validator (LAWS law 2): every material id
//! the packs name in `friction.ron` must be known, and every material (engineering
//! row or rock) must carry a self pair, which the geometric-mean fallback reads.
//! Law ranges and process zones are checked with the materials themselves, in
//! `MaterialTable`.

use creeer_data::Data;
use creeer_materials::{FrictionTable, MaterialTable};
use creeer_terrain::geology::rocks::RockTable;

/// `(pair count, errors)` for `data`'s merged friction table against its materials.
pub(super) fn check(data: &Data, rocks: &RockTable) -> (usize, Vec<String>) {
    let f = match FrictionTable::from_data(data) {
        Ok(f) => f,
        Err(e) => return (0, vec![e]),
    };
    let count = f.pairs().count();
    let Ok(mats) = MaterialTable::from_data(data) else {
        return (count, Vec::new());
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
    for id in ids {
        if f.self_mu(id).is_none() {
            errors.push(format!("friction: {id:?} has no self pair"));
        }
    }
    (count, errors)
}
