//! Client-side compound-convex solid mesh cache (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! Rebuilds flat-shaded `bark` and `inner` (`CutWood`/`Natural`) GPU meshes only when an entity's
//! or standing tree's `SolidSpec` bytes change. Crisp chalk cut-line preview lives in
//! [`crate::solid_preview`].

pub use crate::solid_preview::work_label;

use crate::planet_view::PlanetView;
use crate::tree_view::TreeView;
use creeer_math::Frame64;
use creeer_math::codec::Reader;
use creeer_math::glam::Vec3;
use creeer_net::entity::{EntityId, Kind};
use creeer_render::{
    Camera, DebugLines, Instance, Material, MeshArena, MeshData, MeshId, MeshVertex, Scene,
};
use creeer_server::client::Connection;
use creeer_sim::solid::codec::SolidSpec;
use creeer_sim::solid::work::WorkKind;
use creeer_sim::solid::{FaceSurface, SolidBody};
use creeer_sim::trees::spine;
use std::collections::BTreeMap;

/// Warm sapwood and bark fallback colors (linear RGB).
const SAPWOOD: [f32; 3] = [0.46, 0.34, 0.21];
const BARK: [f32; 3] = [0.14, 0.10, 0.07];

#[derive(Clone, Debug)]
struct CachedSolid {
    hash: u64,
    solid: SolidBody,
    bark: Option<MeshId>,
    inner: Option<MeshId>,
}

/// Client-side GPU mesh cache and blade-orientation state for editable solids.
#[derive(Debug, Default)]
pub struct SolidView {
    entities: BTreeMap<EntityId, CachedSolid>,
    standing: BTreeMap<u64, CachedSolid>,
    /// Player wrist orientation (`false`: across grain, `true`: along grain / cleave).
    pub blade_turned: bool,
    /// Last frame's planned work action under the crosshair (for HUD prompt).
    pub planned: Option<WorkKind>,
}

impl SolidView {
    pub(crate) fn entity_solid(&self, id: EntityId) -> Option<&SolidBody> {
        self.entities.get(&id).map(|c| &c.solid)
    }

    pub(crate) fn standing_solid(&self, id: u64) -> Option<&SolidBody> {
        self.standing.get(&id).map(|c| &c.solid)
    }

    /// Draws all editable solids, carved standing-tree notches, and live chalk cut-line preview.
    pub fn draw_planet(
        planet: &mut PlanetView,
        camera: &Camera,
        arena: &mut MeshArena,
        scene: &mut Scene,
        lines: &mut DebugLines,
    ) {
        let target = planet
            .walking
            .then(|| crate::planet_aim::target(planet, camera))
            .flatten();
        let c = &planet.session.connection;
        planet.solids.emit_entities(c, arena, scene);
        if let Some(trees) = &planet.trees {
            planet.solids.emit_standing_notches(trees, c, arena, scene);
        }
        if planet.walking {
            static TOOLS: std::sync::OnceLock<Vec<creeer_sim::tools::Tool>> =
                std::sync::OnceLock::new();
            let tools = TOOLS.get_or_init(|| {
                creeer_sim::tools::Tool::all(&crate::content::data()).unwrap_or_default()
            });
            planet.solids.draw_cut_preview(
                camera,
                &planet.session.connection,
                planet.trees.as_ref(),
                target.as_ref(),
                (tools, planet.wielding),
                lines,
            );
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
            if self.entities.get(&id).is_none_or(|c| c.hash != h)
                && let Some(cached) = build_cached(&sol.spec, h, arena)
            {
                self.entities.insert(id, cached);
            }
            let Some(cached) = self.entities.get(&id) else {
                continue;
            };
            let is_wood = cached.solid.grain.is_some();
            let inner_color = sol.matter.colour.map(srgb_to_linear).unwrap_or(if is_wood {
                SAPWOOD
            } else {
                [0.35, 0.35, 0.36]
            });
            let frame = Frame64::new(pose.position, pose.orientation);
            if let Some(mesh) = cached.bark {
                scene.add(
                    mesh,
                    Instance {
                        frame,
                        scale: Vec3::ONE,
                        material: Material::dielectric(BARK, 0.92),
                        heat: None,
                    },
                );
            }
            if let Some(mesh) = cached.inner {
                scene.add(
                    mesh,
                    Instance {
                        frame,
                        scale: Vec3::ONE,
                        material: Material::dielectric(
                            inner_color,
                            if is_wood { 0.78 } else { 0.86 },
                        ),
                        heat: None,
                    },
                );
            }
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
            if cut.felled || cut.solid.is_empty() {
                continue;
            }
            let Some((standing, _)) = trees.find_standing(tree_id) else {
                continue;
            };
            live.push(tree_id);
            let h = fnv64(&cut.solid);
            if self.standing.get(&tree_id).is_none_or(|c| c.hash != h)
                && let Some(cached) = build_cached(&cut.solid, h, arena)
            {
                self.standing.insert(tree_id, cached);
            }
            let Some(cached) = self.standing.get(&tree_id) else {
                continue;
            };
            let species = &trees.forest().species[usize::from(standing.species)];
            let turn =
                spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
            let frame = Frame64::new(standing.base, turn);
            let bark_col = srgb_to_linear(species.bark);
            if let Some(mesh) = cached.bark {
                scene.add(
                    mesh,
                    Instance {
                        frame,
                        scale: Vec3::ONE,
                        material: Material::dielectric(bark_col, 0.92),
                        heat: None,
                    },
                );
            }
            if let Some(mesh) = cached.inner {
                scene.add(
                    mesh,
                    Instance {
                        frame,
                        scale: Vec3::ONE,
                        material: Material::dielectric(SAPWOOD, 0.76),
                        heat: None,
                    },
                );
            }
        }
        self.standing.retain(|id, _| live.contains(id));
    }
}

fn build_cached(bytes: &[u8], hash: u64, arena: &mut MeshArena) -> Option<CachedSolid> {
    let spec: SolidSpec = Reader::new(bytes).get().ok()?;
    let solid = SolidBody::from_spec(spec);
    let (bark_data, inner_data) = solid_to_meshes(&solid);
    Some(CachedSolid {
        hash,
        solid,
        bark: bark_data.map(|m| arena.add(&m)),
        inner: inner_data.map(|m| arena.add(&m)),
    })
}

fn solid_to_meshes(solid: &SolidBody) -> (Option<MeshData>, Option<MeshData>) {
    let (mut bark, mut inner) = (MeshData::default(), MeshData::default());
    for cell in &solid.cells {
        for face in &cell.faces {
            if face.ring.len() < 3 {
                continue;
            }
            let target = match face.surface {
                FaceSurface::Bark => &mut bark,
                FaceSurface::CutWood | FaceSurface::Natural => &mut inner,
            };
            let Ok(base) = u32::try_from(target.vertices.len()) else {
                continue;
            };
            let n = face.normal.as_vec3().to_array();
            for &vi in &face.ring {
                target
                    .vertices
                    .push(MeshVertex::plain(cell.vertices[vi].as_vec3().to_array(), n));
            }
            let m = u32::try_from(face.ring.len()).unwrap_or(0);
            for k in 1..m.saturating_sub(1) {
                target
                    .indices
                    .extend_from_slice(&[base, base + k, base + k + 1]);
            }
        }
    }
    let opt = |m: MeshData| (!m.indices.is_empty()).then_some(m);
    (opt(bark), opt(inner))
}

fn fnv64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn srgb_to_linear(rgb: [u8; 3]) -> [f32; 3] {
    rgb.map(|c| {
        let s = f32::from(c) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    })
}
