//! A terrain chunk's mesh for the GPU (`PlanetView`'s streamer builds them).

use crate::ground_look::GroundLook;
use creeer_render::{TerrainMeshData, TerrainVertex};
use creeer_terrain::Terrain;
use creeer_terrain::chunk::ChunkKey;

/// How many cells deep the ground's layers fade below the natural surface where it is dug: over
/// fewer, a dug rim's steep round took them off within a triangle or two, in a saw-tooth.
const FADE_CELLS: f64 = 3.0;

/// A chunk mesh for the GPU: rock colours, openness, roughness, and the ground's layers on it
/// (`GroundLook`). A dug wall's level bands meet in a ramp two cells deep (`Bands::beyond`), and
/// the layers fade over three cells below the natural surface: a colour that changed at once
/// between two vertices was drawn as a saw-tooth or a checker of the cells (G2.11 L2).
pub fn render_mesh(terrain: &Terrain, key: ChunkKey) -> Option<TerrainMeshData> {
    let mesh = terrain.mesh_chunk(key)?;
    let rocks = &terrain.planet().geology.rocks.rocks;
    let look = GroundLook::current();
    let origin = key.origin();
    // A vertex lies up to half a cell off the natural surface it approximates: only deeper is
    // it dug.
    let tolerance = 0.5 * key.cell_size() + 0.05;
    let mut heights = terrain.heights().sampler(key.cell_size());
    let mut bands = terrain.bands(key);
    let colour = |rock: u16| rocks.get(usize::from(rock)).map_or([128; 3], |r| r.color);
    let vertices = (0..mesh.positions.len())
        .map(|v| {
            let (p, n, m) = (mesh.positions[v], mesh.normals[v], mesh.materials[v]);
            // Cap vertices stand for the surface point they are shaded as.
            let at = origin + mesh.anchor(v).as_dvec3();
            let color = match bands.beyond(at, m) {
                Some((other, share)) => blend(colour(m), colour(other), share),
                None => colour(m),
            };
            let surface = (at, n.as_dvec3());
            let dug = (tolerance, FADE_CELLS * key.cell_size());
            let (cover, forest) = look.cover_on(terrain, &mut heights, surface, m, dug);
            TerrainVertex::new(p, n, mesh.openness[v], color, 0.88)
                .with_coarser(mesh.coarse_normals[v], mesh.morph[v])
                .with_cover(cover)
                .with_forest(forest)
        })
        .collect();
    let index = |i: usize| u32::try_from(i).expect("chunk mesh too large");
    Some(TerrainMeshData {
        vertices,
        surface_indices: index(mesh.surface_indices),
        caps: mesh
            .cap_faces
            .clone()
            .map(|r| (index(r.start), index(r.end))),
        indices: mesh.indices,
        #[allow(clippy::cast_possible_truncation)] // chunk sizes fit f32
        chunk_size: key.size() as f32,
    })
}

/// sRGB colour `a` with `share` of `b` mixed in, in linear light (as the shader blends).
fn blend(a: [u8; 3], b: [u8; 3], share: f32) -> [u8; 3] {
    let linear = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let srgb = |l: f32| {
        let c = if l <= 0.003_130_8 {
            l * 12.92
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0–255
        let byte = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        byte
    };
    std::array::from_fn(|k| srgb(linear(a[k]) * (1.0 - share) + linear(b[k]) * share))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Half of each other's colour meets in the same colour from either side; none is itself.
    #[test]
    fn blends_meet_halfway() {
        let (soil, sandstone) = ([0x6b, 0x4f, 0x35], [0xc2, 0xa8, 0x7a]);
        assert_eq!(blend(soil, sandstone, 0.0), soil);
        assert_eq!(blend(soil, sandstone, 0.5), blend(sandstone, soil, 0.5));
        let mid = blend(soil, sandstone, 0.5);
        assert!((0..3).all(|k| mid[k] > soil[k] && mid[k] < sandstone[k]));
    }

    /// What finding the bands' edges costs a chunk's mesh: the bridge site's gully dug into
    /// gentle land, its chunks on the finest four levels meshed, shaded, and their edges found
    /// alone (`cargo test --release -p creeer_client --lib bands_cost -- --ignored --nocapture`).
    #[test]
    #[ignore = "slow: a measurement"]
    fn bands_cost() {
        use creeer_terrain::edits::{Brush, Edit};
        use creeer_terrain::{Planet, elevation::fibonacci_sphere};
        use std::time::Instant;
        let data = creeer_data::Data::base();
        let t = Terrain::new(Planet::load(&data, "planets/home.ron").expect("home.ron"));
        let up = fibonacci_sphere(20_000)
            .find(|&d| (50.0..300.0).contains(&t.surface_height(d)))
            .expect("gentle land");
        let ground = up * (t.planet().datum.radius(up) + t.surface_height(up));
        let (_, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        let below = up * 0.533;
        let (a, b) = (ground + north * 6.0 - below, ground - north * 6.0 - below);
        t.edit(Edit::Dig(Brush::Capsule {
            a,
            b,
            radius: 1.267,
        }));
        for level in 0..4u8 {
            let key = ChunkKey::containing(ground, level);
            let (mut mesh, mut shaded, mut edges) = (f64::MAX, f64::MAX, f64::MAX);
            for _ in 0..5 {
                let start = Instant::now();
                let m = t.mesh_chunk(key).expect("a mesh");
                mesh = mesh.min(start.elapsed().as_secs_f64());
                let start = Instant::now();
                let _ = render_mesh(&t, key);
                shaded = shaded.min(start.elapsed().as_secs_f64());
                let start = Instant::now();
                let mut bands = t.bands(key);
                for v in 0..m.positions.len() {
                    let _ = bands.beyond(key.origin() + m.anchor(v).as_dvec3(), m.materials[v]);
                }
                edges = edges.min(start.elapsed().as_secs_f64());
            }
            println!(
                "level {level}: meshed {:.2} ms, with its shading {:.2} ms, the edges alone {:.2} ms",
                mesh * 1e3,
                shaded * 1e3,
                edges * 1e3
            );
        }
    }
}
