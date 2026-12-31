//! What a thing is called by sight (ADR-0169): what it is made of, in the word anyone would use
//! (`data/names.ron`), and its shape: "clay pot", "tin bar", "heap of charcoal". For showing only:
//! nothing in the game acts on it (LAWS 7), and it tells no more than the senses do (LAWS 8).

use super::kit::Densities;
use super::{Bulk, Form, Item};
use creeer_data::Data;
use creeer_data::merge::ron_list;
use serde::Deserialize;
use std::collections::BTreeMap;

/// Where the words are kept in a pack.
pub const NAMES: &str = "names.ron";
/// Grains at least so large (m) lie as a heap of pieces; finer, of powder.
pub const PIECES: f64 = 0.008;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    name: String,
    called: String,
}

/// Each material's word, from the packs.
///
/// # Errors
/// If the file does not load.
pub(super) fn words(data: &Data) -> Result<BTreeMap<String, String>, String> {
    let rows = data
        .table("names", NAMES)
        .merge(ron_list, |n: &Named| &n.name)
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(|n| (n.name, n.called)).collect())
}

/// What a solid of `material` measuring `size` (m, any order) is called, if it is `plain`: of no
/// wood, whose words tell its shape.
pub fn solid(d: &Densities, material: &str, size: [f64; 3]) -> String {
    let word = d.called(material);
    let mut size = size;
    size.sort_by(|a, b| b.total_cmp(a));
    let [long, wide, thick] = size;
    use creeer_materials::engineering::Kind;
    let kind = d.material(material).map(|m| m.kind);
    if matches!(kind, Some(Kind::Hide | Kind::Wood)) || (thick <= 0.004 && wide >= 0.02) {
        // (Cloth, hide, bast, charcoal; and a sheet of anything.)
        return format!("piece of {word}");
    }
    let rock = d.breaks(material).is_some();
    if long >= 2.0 * wide && wide <= 2.5 * thick {
        return format!("{word} {}", if rock { "block" } else { "bar" });
    }
    if long >= 4.0 * thick {
        return format!("{word} slab");
    }
    if long < 0.12 {
        return format!("piece of {word}");
    }
    format!("{word} block")
}

fn loose(d: &Densities, b: &Bulk) -> Option<String> {
    let most = b.composition.iter().max_by(|x, y| x.1.total_cmp(&y.1))?;
    let word = d.called(&most.0);
    Some(if b.phase_fraction_solid < 0.5 {
        format!("molten {word}")
    } else {
        format!("heap of {word}")
    })
}

/// What `item` is called; none for a made thing (its own word tells it) and for wood (whose
/// words tell its shape: a stick, a board).
pub fn item(d: &Densities, item: &Item) -> Option<String> {
    let piece = match item {
        Item::Bulk(b) => return loose(d, b),
        Item::Made(_) => return None,
        Item::Piece(p, _) => p,
    };
    if d.is_wood(&piece.material) && d.token(&piece.material) == Some("timber") {
        return None;
    }
    let word = d.called(&piece.material);
    let size = piece.form.extents();
    if let Some(inner) = d.cavity(piece) {
        let wide = inner.x.min(inner.z);
        let long = inner.x.max(inner.z);
        let deep = inner.y >= 0.75 * wide && long <= 1.8 * wide;
        return Some(format!("{word} {}", if deep { "pot" } else { "mould" }));
    }
    if piece.inside().is_some() {
        return Some(format!("{word} pipe"));
    }
    Some(match piece.form {
        Form::Block { .. } => solid(d, &piece.material, size),
        Form::Rod { .. } => format!("{word} rod"),
        Form::Ball { .. } => format!("{word} ball"),
        Form::Lump { .. } => format!("piece of {word}"),
    })
}

#[cfg(test)]
#[path = "called_tests.rs"]
mod tests;
