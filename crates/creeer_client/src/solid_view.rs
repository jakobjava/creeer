//! Client-side compound-convex solid mesh cache (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! Rebuilds GPU meshes only when an entity's or standing tree's `SolidSpec` bytes (or the
//! paint its species dictates) change. A solid's bark faces are drawn as the uncut trunk is —
//! its species' palette bark token through the procedural tree-bark shader, smooth normals,
//! the tree's own tone — and its cut faces as a log's ends (`solid_meshes.rs`), so striking a
//! tree once changes only the notch, never the bark's colour or pattern. No cut-line is
//! previewed (LAWS.md law 8, ADR-0053): the crosshair shows where the edge lands, and the
//! notch the player cut is the only mark.

use crate::physics_sandbox::PhysicsSnapshot;
use crate::planet_view::PlanetView;
use crate::solid_meshes::{
    CUT_TOKEN, HeightMode, SolidPaint, plain_paints, solid_to_meshes, trunk_height_mode,
};
use crate::tree_draw::{Foliage, Mass, lod_for_distance};
use crate::tree_view::TreeView;
use creeer_math::Frame64;
use creeer_math::codec::Reader;
use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_net::entity::{EntityId, Kind};
use creeer_render::{Instance, Material, MeshArena, MeshData, MeshId, SURROUNDINGS, Scene};
use creeer_server::client::Connection;
use creeer_sim::solid::SolidBody;
use creeer_sim::solid::codec::SolidSpec;
use creeer_sim::trees::Species;
use creeer_sim::trees::spine;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Debug)]
struct CachedSolid {
    hash: u64,
    paint: SolidPaint,
    bark: Option<MeshId>,
    cut: Option<MeshId>,
    natural: Option<MeshId>,
    /// Canonical (grain-up) frame back to the solid's: composed into every instance frame.
    to_mesh: DQuat,
}

/// Client-side GPU mesh cache and blade-orientation state for editable solids.
#[derive(Debug, Default)]
pub struct SolidView {
    entities: BTreeMap<EntityId, CachedSolid>,
    standing: BTreeMap<u64, CachedSolid>,
    /// Player wrist orientation (`false`: across grain, `true`: along grain / cleave).
    /// The player turns what is held (LAWS.md law 6); the server reads it as the edge's
    /// direction at the contact. It is never shown as a predicted cut (law 8, ADR-0053).
    pub blade_turned: bool,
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

    /// Emits GPU instances for all replicated `Kind::Solid` entities.
    pub fn emit_entities(&mut self, conn: &Connection, arena: &mut MeshArena, scene: &mut Scene) {
        let poses = conn.poses();
        let mut live = Vec::new();
        for (&id, kind) in &conn.kinds {
            let Kind::Solid(sol) = kind else {
                continue;
            };
            let Some(pose) = poses.get(&id).copied() else {
                continue;
            };
            live.push(id);
            let h = fnv64(&sol.spec);
            // Rebuild only on a spec change: a solid's paint (its species, tokens) never
            // changes under the same spec bytes, and the palette loads once.
            let stale = self.entities.get(&id).is_none_or(|c| c.hash != h);
            if stale && let Some(solid) = decode_solid(&sol.spec) {
                let paint = entity_paint(id, &solid, sol.matter.colour);
                let cached = build_cached(solid, paint, h, arena);
                self.entities.insert(id, cached);
            }
            let Some(cached) = self.entities.get(&id) else {
                continue;
            };
            let frame = Frame64::new(pose.position, pose.orientation * cached.to_mesh);
            emit_paint(cached, frame, scene);
        }
        self.entities.retain(|id, _| live.contains(id));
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
            let Some((standing, _)) = trees.find_standing(tree_id) else {
                continue;
            };
            live.push(tree_id);
            let h = fnv64(&cut.solid);
            let species = &trees.forest().species[usize::from(standing.species)];
            let stale = self.standing.get(&tree_id).is_none_or(|c| c.hash != h);
            if stale && let Some(solid) = decode_solid(&cut.solid) {
                let mut paint = standing_paint(species, &standing, &solid);
                // A felled stump's top is its sever face (cut wood, drawn); only a
                // standing stem's top continues into the trunk above (hidden cap).
                if cut.felled {
                    paint.open_top = false;
                }
                let cached = build_cached(solid, paint, h, arena);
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
        self.standing.retain(|id, _| live.contains(id));
    }
}

/// Adds one instance of each of a cached solid's meshes, in its paint's materials.
fn emit_paint(cached: &CachedSolid, frame: Frame64, scene: &mut Scene) {
    let (paint, bark, cut, natural) = (&cached.paint, cached.bark, cached.cut, cached.natural);
    for (mesh, material, heat) in [
        (bark, paint.bark_material, paint.bark_heat),
        (cut, paint.cut_material, paint.cut_heat),
        (natural, paint.natural_material, paint.natural_heat),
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

fn build_cached(
    solid: SolidBody,
    paint: SolidPaint,
    hash: u64,
    arena: &mut MeshArena,
) -> CachedSolid {
    let (bark_data, cut_data, natural_data, to_mesh) = solid_to_meshes(&solid, &paint);
    let add = |arena: &mut MeshArena, m: MeshData| (!m.indices.is_empty()).then(|| arena.add(&m));
    CachedSolid {
        hash,
        paint,
        bark: add(arena, bark_data),
        cut: add(arena, cut_data),
        natural: add(arena, natural_data),
        to_mesh,
    }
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
    let variation = species.form.color_variation.clamp(0.0, 0.35) as f32;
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
        bark_material,
        bark_heat: Some(SURROUNDINGS),
        cut_material,
        cut_heat: Some(SURROUNDINGS),
        natural_material: cut_material,
        natural_heat: Some(SURROUNDINGS),
    }
}

/// A replicated solid entity's paint. A felled log promoted to a solid keeps its species'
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
        #[allow(clippy::cast_possible_truncation)]
        let variation = species.form.color_variation.clamp(0.0, 0.35) as f32;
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
            bark_material: Material::tree(seed, 1.0, variation),
            bark_heat: Some(SURROUNDINGS),
            cut_material: Material::part(tone, seed, 1.0),
            cut_heat: Some(SURROUNDINGS),
            natural_material: plain_inner,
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
        bark_material,
        bark_heat: None,
        cut_material: if wood {
            Material::part(tone, seed, 1.0)
        } else {
            inner
        },
        cut_heat: None,
        natural_material: inner,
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

/// The species whose living wood a solid's material names (a promoted felled log's material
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

fn fnv64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Hangs two foliage clusters on a born branch solid: at 55% and 80% of its pith arc,
/// sized by the branch left beyond the point (the standing crown's hang law), posed
/// with the branch body so the leaves move with the wood they grew on.
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_branch_foliage(
    out: &mut PhysicsSnapshot,
    pose_pos: DVec3,
    pose_turn: DQuat,
    pith_local: &[DVec3],
    seed: u64,
    species_idx: u16,
    variation: f32,
    mass: Mass,
    eye: DVec3,
) {
    if pith_local.len() < 2 {
        return;
    }
    let arc: Vec<f64> = {
        let mut acc = vec![0.0];
        for w in pith_local.windows(2) {
            acc.push(acc.last().copied().unwrap_or(0.0) + (w[1] - w[0]).length());
        }
        acc
    };
    let total = acc_total(&arc);
    if total <= 0.0 {
        return;
    }
    for frac in [0.55, 0.8] {
        let target = frac * total;
        let mut point = *pith_local.last().expect("pith");
        let mut tangent = pith_local[1] - pith_local[0];
        for (i, w) in pith_local.windows(2).enumerate() {
            let seg = (w[1] - w[0]).length();
            if target <= arc[i] + seg {
                let t = if seg > 0.0 {
                    ((target - arc[i]) / seg).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                point = w[0].lerp(w[1], t);
                tangent = w[1] - w[0];
                break;
            }
        }
        let centre = pose_pos + pose_turn * point;
        let up = centre.normalize();
        let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        let tangent_world = pose_turn * tangent;
        let yaw = creeer_math::det::atan2(tangent_world.dot(east), tangent_world.dot(north));
        let turn = DQuat::from_rotation_arc(DVec3::Y, up) * DQuat::from_rotation_y(yaw);
        let left = total * (1.0 - frac);
        out.foliage.push(Foliage {
            centre,
            turn,
            half: DVec3::new(0.50 * left, 0.38 * left, 0.46 * left).max(DVec3::splat(0.26)),
            mass,
            species: species_idx,
            lod: lod_for_distance((centre - eye).length()),
            seed,
            variation,
        });
    }
}

fn acc_total(arc: &[f64]) -> f64 {
    arc.last().copied().unwrap_or(0.0)
}

#[cfg(test)]
#[path = "solid_view_tests.rs"]
mod tests;
