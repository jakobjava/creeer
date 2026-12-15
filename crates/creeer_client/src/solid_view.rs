//! Client-side compound-convex solid mesh cache (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! Rebuilds GPU meshes only when an entity's or standing tree's `SolidSpec` bytes (or the
//! paint its species dictates) change. A solid's bark faces are drawn as the uncut trunk is —
//! its species' palette bark token through the procedural tree-bark shader, smooth normals,
//! the tree's own tone — and its cut faces as a log's ends (`solid_meshes.rs`), so striking a
//! tree once changes only the notch, never the bark's colour or pattern. No cut-line is
//! previewed (LAWS.md law 8, ADR-0053): the crosshair shows where the edge lands, and the
//! notch the player cut is the only mark.

use crate::planet_view::PlanetView;
use crate::solid_meshes::{
    CUT_TOKEN, HeightMode, SolidPaint, plain_paints, solid_to_meshes, trunk_height_mode,
};
use crate::tree_view::TreeView;
use creeer_math::Frame64;
use creeer_math::codec::Reader;
use creeer_math::glam::{DQuat, Vec3};
use creeer_net::entity::EntityId;
use creeer_render::{Instance, Material, MeshArena, MeshData, MeshId, SURROUNDINGS, Scene};
use creeer_server::client::Connection;
use creeer_sim::solid::SolidBody;
use creeer_sim::solid::codec::SolidSpec;
use creeer_sim::trees::Species;
use creeer_sim::trees::spine;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub(crate) struct CachedSolid {
    pub(crate) hash: u64,
    pub(crate) paint: SolidPaint,
    pub(crate) bark: Option<MeshId>,
    pub(crate) cut: Option<MeshId>,
    pub(crate) natural: Option<MeshId>,
    /// Scribe/prick marks on its faces (dark ribbons, `solid_marks.rs`).
    pub(crate) marks: Option<MeshId>,
    /// Chalk marks on its faces (pale ribbons), when any were laid.
    pub(crate) chalk_marks: Option<MeshId>,
    /// Canonical (grain-up) frame back to the solid's: composed into every instance frame.
    pub(crate) to_mesh: DQuat,
}

/// Client-side GPU mesh cache for editable solids.
#[derive(Debug, Default)]
pub struct SolidView {
    /// Per drawn piece: (entity, piece solid id) — a compound crown's root
    /// piece keys by its entity id; its branch pieces by their solid ids.
    pub(crate) entities: BTreeMap<(EntityId, u32), CachedSolid>,
    standing: BTreeMap<u64, CachedSolid>,
    /// The spec bytes each standing entry was built from (one clone per
    /// rebuild, never per frame): staleness is byte equality against these,
    /// so an unchanged solid costs a memcmp, not an FNV fold (m14(c)).
    standing_specs: BTreeMap<u64, Vec<u8>>,
}

impl SolidView {
    /// Draws all editable solids and carved standing-tree notches: what is, never what a
    /// strike will do (LAWS.md law 8, ADR-0053).
    pub fn draw_planet(planet: &mut PlanetView, arena: &mut MeshArena, scene: &mut Scene) {
        let c = &planet.session.connection;
        planet.solids.emit_entities(c, arena, scene);
        if let Some(trees) = &planet.trees {
            planet.solids.emit_standing_notches(trees, c, arena, scene);
        }
    }

    /// Emits carved standing-tree lower trunks (`TreeCut.solid`) in their exact leaned frame.
    pub fn emit_standing_notches(
        &mut self,
        trees: &TreeView,
        conn: &Connection,
        arena: &mut MeshArena,
        scene: &mut Scene,
    ) {
        let mut live = Vec::new();
        for (&tree_id, cut) in &conn.trees {
            if cut.solid.is_empty() {
                continue;
            }
            // The standing tree alone (no grown `Tree`: this drew every frame beside a
            // notched tree only to discard the clone — the paint needs the tree's data).
            let Some((standing, forest)) = trees.standing(tree_id) else {
                continue;
            };
            live.push(tree_id);
            let species = &forest.species[usize::from(standing.species)];
            // Staleness by byte equality against the spec cached at rebuild
            // (a memcmp, m14(c)): no FNV fold over the whole spec per frame,
            // so frame work is independent of cut history. A same-length
            // change differs here exactly as a longer one does.
            let stale = self
                .standing_specs
                .get(&tree_id)
                .is_none_or(|s| s.as_slice() != cut.solid.as_slice());
            if stale && let Some(solid) = decode_solid(&cut.solid) {
                let h = fnv64(&cut.solid);
                let mut paint = standing_paint(species, &standing, &solid);
                // A down stump's top is its sever face (cut wood, drawn); only a
                // standing stem's top continues into the trunk above (hidden cap).
                if cut.down {
                    paint.open_top = false;
                }
                let old = self.standing.get(&tree_id);
                let cached = build_cached(solid, paint, h, arena, old);
                self.standing_specs.insert(tree_id, cut.solid.clone());
                self.standing.insert(tree_id, cached);
            }
            let Some(cached) = self.standing.get(&tree_id) else {
                continue;
            };
            let turn =
                spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
            let frame = Frame64::new(standing.base, turn * cached.to_mesh);
            emit_paint(cached, frame, scene);
        }
        let dead: Vec<u64> = self
            .standing
            .keys()
            .filter(|id| !live.contains(id))
            .copied()
            .collect();
        for id in dead {
            self.standing_specs.remove(&id);
            if let Some(cached) = self.standing.remove(&id) {
                free_cached(arena, &cached);
            }
        }
    }
}

/// Adds one instance of each of a cached solid's meshes, in its paint's materials.
pub(crate) fn emit_paint(cached: &CachedSolid, frame: Frame64, scene: &mut Scene) {
    let (paint, bark, cut, natural) = (&cached.paint, cached.bark, cached.cut, cached.natural);
    // Marks are drawn in their matter's own colours (a dark groove, pale
    // chalk), never the face's: plain vertices take the instance material.
    let mark_material = Material::dielectric([0.16, 0.11, 0.08], 1.0);
    let chalk_material = Material::dielectric([0.92, 0.91, 0.87], 1.0);
    for (mesh, material, heat) in [
        (bark, paint.bark_material, paint.bark_heat),
        (cut, paint.cut_material, paint.cut_heat),
        (natural, paint.natural_material, paint.natural_heat),
        (cached.marks, mark_material, paint.cut_heat),
        (cached.chalk_marks, chalk_material, paint.cut_heat),
    ] {
        if let Some(mesh) = mesh {
            scene.add(
                mesh,
                Instance {
                    frame,
                    scale: Vec3::ONE,
                    material,
                    heat,
                },
            );
        }
    }
}

/// Builds a solid's meshes into the arena, reusing the previous build's mesh ids where
/// they exist (a rebuild on every cut replaces in place instead of orphaning the old
/// meshes in the append-only arena) and freeing any whose paint vanished.
pub(crate) fn build_cached(
    solid: SolidBody,
    paint: SolidPaint,
    hash: u64,
    arena: &mut MeshArena,
    old: Option<&CachedSolid>,
) -> CachedSolid {
    let (bark_data, cut_data, natural_data, to_mesh) = solid_to_meshes(&solid, &paint);
    // Marks ride the same rebuild (the spec hash already changes when a
    // mark is laid): dark scribe/prick ribbons and pale chalk, batched.
    let marks_data = crate::solid_marks::marks_to_mesh(&solid, &paint, false);
    let chalk_data = crate::solid_marks::marks_to_mesh(&solid, &paint, true);
    CachedSolid {
        hash,
        paint,
        bark: put_mesh(arena, old.and_then(|o| o.bark), &bark_data),
        cut: put_mesh(arena, old.and_then(|o| o.cut), &cut_data),
        natural: put_mesh(arena, old.and_then(|o| o.natural), &natural_data),
        marks: put_mesh(arena, old.and_then(|o| o.marks), &marks_data),
        chalk_marks: put_mesh(arena, old.and_then(|o| o.chalk_marks), &chalk_data),
        to_mesh,
    }
}

/// One mesh of a rebuild: replaced in its old id, freed if the new mesh is empty, added
/// if the old build had none.
fn put_mesh(arena: &mut MeshArena, old: Option<MeshId>, mesh: &MeshData) -> Option<MeshId> {
    if mesh.indices.is_empty() {
        if let Some(id) = old {
            arena.remove(id);
        }
        None
    } else {
        Some(match old {
            Some(id) => arena.replace(id, mesh),
            None => arena.add(mesh),
        })
    }
}

/// Frees every mesh a cached solid holds (it left view, or its stem was down).
pub(crate) fn free_cached(arena: &mut MeshArena, cached: &CachedSolid) {
    for id in [
        cached.bark,
        cached.cut,
        cached.natural,
        cached.marks,
        cached.chalk_marks,
    ]
    .into_iter()
    .flatten()
    {
        arena.remove(id);
    }
}

/// The material glowing at the solid's replicated surface
/// temperature (fire step 9): the spec's heat state rode the wire
/// since protocol 51, so the paint reads it — Planck colour and
/// strength above the Draper point, the base material unchanged
/// below (continuous from zero strength: no pop, LAWS 4).
fn glowing(material: Material, solid: &SolidBody) -> Material {
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // presentation only
    let celsius = (solid.heat.surface_k - 273.15) as f32;
    crate::physics_view::incandescent(material, celsius)
}

pub(crate) fn decode_solid(bytes: &[u8]) -> Option<SolidBody> {
    let spec: SolidSpec = Reader::new(bytes).get().ok()?;
    Some(SolidBody::from_spec(spec))
}

/// A standing tree's paint: its species' bark (and marks) tokens, its own bark tone and
/// colour variation (the very values its uncut mesh is instanced with), the trunk's vertex
/// tone (`0.5`) and occlusion/height law — so the promoted lower stem is the uncut trunk,
/// cut by the notch. Cut faces take the log-end token at a fresh tone of the tree's own.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub(crate) fn standing_paint(
    species: &Species,
    standing: &creeer_sim::trees::Standing,
    solid: &SolidBody,
) -> SolidPaint {
    let wood = solid.grain.is_some();
    let variation = crate::tree_draw::tree_variation(species);
    let bark_material = Material::tree(
        crate::tree_draw::standing_tone(standing.seed),
        1.0,
        variation,
    );
    let (tone, seed) = crate::part_view::tone_seed(standing.id.wrapping_mul(64));
    let cut_material = Material::part(tone, seed, 1.0);
    SolidPaint {
        bark_token: token_of_bark(species, wood),
        marks_token: species.tokens.marks.as_deref().and_then(token_index),
        bark_tone: 0.5,
        open_top: true,
        height: trunk_height_mode(species, standing.dbh, standing.seed),
        cut_token: wood.then(|| token_index(CUT_TOKEN)).flatten(),
        ring_width_m: species.growth.ring_width as f32,
        sapwood_m: species.growth.sapwood as f32,
        bark_m: species.growth.bark as f32,
        bark_material: glowing(bark_material, solid),
        bark_heat: Some(SURROUNDINGS),
        cut_material: glowing(cut_material, solid),
        cut_heat: Some(SURROUNDINGS),
        natural_material: glowing(cut_material, solid),
        natural_heat: Some(SURROUNDINGS),
    }
}

/// A replicated solid entity's paint. A down log promoted to a solid keeps its species'
/// bark token and its log rod's tone and pattern seed (the key `tree_view` draws it by,
/// `entity << 20`, bark span salt 32 in `tree_draw::felled_stem`), so bucking or limbing it
/// does not repaint it; a nameless wooden piece keeps the plain bark colour and gains the
/// log-end cut token; anything else is plain in its matter colour, carried in sRGB once.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn entity_paint(
    id: EntityId,
    solid: &SolidBody,
    matter_colour: Option<[u8; 3]>,
) -> SolidPaint {
    let wood = solid.grain.is_some();
    let species = wood
        .then(|| species_for_material(&solid.material))
        .flatten();
    if let Some(species) = species {
        let rod_key = (u64::from(id.0) << 20).wrapping_mul(64).wrapping_add(32);
        let (tone, seed) = crate::part_view::tone_seed(rod_key);
        let variation = crate::tree_draw::tree_variation(species);
        let (_, plain_inner) = plain_paints(matter_colour, true);
        return SolidPaint {
            bark_token: token_of_bark(species, true),
            marks_token: species.tokens.marks.as_deref().and_then(token_index),
            bark_tone: tone,
            open_top: false,
            height: HeightMode::Flat,
            cut_token: token_index(CUT_TOKEN),
            ring_width_m: species.growth.ring_width as f32,
            sapwood_m: species.growth.sapwood as f32,
            bark_m: species.growth.bark as f32,
            bark_material: glowing(Material::tree(seed, 1.0, variation), solid),
            bark_heat: Some(SURROUNDINGS),
            cut_material: glowing(Material::part(tone, seed, 1.0), solid),
            cut_heat: Some(SURROUNDINGS),
            natural_material: glowing(plain_inner, solid),
            natural_heat: Some(SURROUNDINGS),
        };
    }
    let (bark_material, inner) = plain_paints(matter_colour, wood);
    let (tone, seed) = crate::part_view::tone_seed(u64::from(id.0));
    SolidPaint {
        bark_token: None,
        marks_token: None,
        bark_tone: 0.5,
        open_top: false,
        height: HeightMode::Flat,
        cut_token: wood.then(|| token_index(CUT_TOKEN)).flatten(),
        ring_width_m: 0.0018,
        sapwood_m: 0.09,
        bark_m: 0.008,
        bark_material: glowing(bark_material, solid),
        bark_heat: None,
        cut_material: glowing(
            if wood {
                Material::part(tone, seed, 1.0)
            } else {
                inner
            },
            solid,
        ),
        cut_heat: None,
        natural_material: glowing(inner, solid),
        natural_heat: None,
    }
}

/// A species' bark token, if the palette has it: the same index the uncut tree's mesh
/// names (`part_meshes::register`, from `species.tokens.bark`).
fn token_of_bark(species: &Species, wood: bool) -> Option<u16> {
    wood.then(|| token_index(&species.tokens.bark)).flatten()
}

/// The palette's tokens by name (loaded once; the renderer holds the same palette).
fn token_index(name: &str) -> Option<u16> {
    static TOKENS: OnceLock<BTreeMap<String, u16>> = OnceLock::new();
    let tokens = TOKENS.get_or_init(|| {
        crate::models::palette().map_or_else(BTreeMap::new, |palette| {
            palette
                .tokens
                .iter()
                .enumerate()
                .filter_map(|(k, t)| u16::try_from(k).ok().map(|k| (t.name.clone(), k)))
                .collect()
        })
    });
    tokens.get(name).copied()
}

/// The species whose living wood a solid's material names (a promoted down log's material
/// is its tree's `species.wood`, `world::solids::ensure_solid`), if any.
fn species_for_material(material: &str) -> Option<&'static Species> {
    static SPECIES: OnceLock<Vec<Species>> = OnceLock::new();
    let species = SPECIES.get_or_init(|| {
        creeer_sim::trees::species::load(&crate::content::data()).unwrap_or_default()
    });
    species
        .iter()
        .find(|s| s.wood == material || s.name == material)
}

pub(crate) fn fnv64(bytes: &[u8]) -> u64 {
    #[cfg(test)]
    FNV64_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Spec hashes taken (tests and benches): lets a frame's hash count be
/// asserted (audit-client m14(c): an unchanged spec hashes never).
#[cfg(test)]
static FNV64_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(test)]
pub(crate) fn fnv64_calls() -> u64 {
    FNV64_CALLS.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) fn reset_fnv64_calls() {
    FNV64_CALLS.store(0, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
#[path = "solid_glow_tests.rs"]
mod glow_tests;
#[cfg(test)]
#[path = "solid_view_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "solid_view_hash_tests.rs"]
mod hash_tests;
