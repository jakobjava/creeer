//! A dug wall's level bands (`bands.rs`, G2.11 L2): their edges blended over two cells, so no
//! triangle jumps from one rock's colour to the next, and natural ground never blended.

use crate::chunk::ChunkKey;
use crate::edits::{Brush, Edit};
use crate::elevation::fibonacci_sphere;
use crate::{Planet, Terrain};
use creeer_math::glam::DVec3;

/// A point of the surface on gentle land, in the middle third of its chunk at `level`.
fn gentle(t: &Terrain, level: u8) -> DVec3 {
    fibonacci_sphere(20_000)
        .filter(|&d| (50.0..300.0).contains(&t.surface_height(d)))
        .map(|up| up * (t.planet().datum.radius(up) + t.surface_height(up)))
        .find(|&p| {
            let key = ChunkKey::containing(p, level);
            let local = (p - key.origin()) / key.size();
            local.min_element() > 0.33 && local.max_element() < 0.67
        })
        .expect("gentle land in the middle of a chunk")
}

/// The bridge site's gully (ADR-0039: 2.3 m across, 1.8 m deep, round-bottomed) dug into
/// gentle land, and the finest chunks it cuts.
fn gully() -> (Terrain, Vec<ChunkKey>) {
    let t = Terrain::new(
        Planet::load(&creeer_data::Data::base(), "planets/home.ron").expect("home.ron"),
    );
    let ground = gentle(&t, 3);
    let up = ground.normalize();
    let (east, north) = crate::geology::deposits::tangent_frame(up);
    let (half, depth) = (1.15, 1.8);
    let radius = 0.5 * (depth + half * half / depth);
    let below = up * (depth - radius);
    let (a, b) = (ground + north * 6.0 - below, ground - north * 6.0 - below);
    t.edit(Edit::Dig(Brush::Capsule { a, b, radius }));
    let mut keys = std::collections::BTreeSet::new();
    for x in [-2.0, -1.0, 0.0, 1.0, 2.0] {
        for y in [-4.0, -2.0, 0.0, 2.0, 4.0] {
            for z in [-1.5, 0.0] {
                keys.insert(ChunkKey::containing(
                    ground + east * x + north * y + up * z,
                    0,
                ));
            }
        }
    }
    (t, keys.into_iter().collect())
}

/// Along every triangle edge between vertices of two rocks, the colours drawn at its ends (each
/// its rock, blended towards the rock beyond its band's edge) step by at most three quarters of
/// the way from one rock to the other: the edge is drawn as a ramp across cells, not a step in
/// one (measured before: every such edge stepped all the way, a saw-tooth and a checker). Where
/// the ground is as it was, nothing is blended.
#[test]
fn a_dug_wall_s_bands_meet_in_ramps_not_steps() {
    let (t, keys) = gully();
    let (mut crossing, mut worst, mut natural) = (0usize, 0.0f32, 0usize);
    for key in keys {
        let Some(m) = t.mesh_chunk(key) else { continue };
        let mut bands = t.bands(key);
        let shown: Vec<(u16, Option<(u16, f32)>)> = (0..m.positions.len())
            .map(|v| {
                let p = key.origin() + m.anchor(v).as_dvec3();
                let rock = m.materials[v];
                let up = p.normalize();
                let natural_surface = t.planet().datum.radius(up) + t.surface_height(p);
                let beyond = bands.beyond(p, rock);
                if p.length() > natural_surface - 0.05 && beyond.is_some() {
                    natural += 1;
                }
                (rock, beyond)
            })
            .collect();
        // The share of rock `other` in what vertex `v` shows.
        let share = |v: usize, other: u16| {
            shown[v]
                .1
                .filter(|(r, _)| *r == other)
                .map_or(0.0, |(_, s)| s)
        };
        for tri in m.indices[..m.surface_indices].as_chunks::<3>().0 {
            for k in 0..3 {
                let (a, b) = (tri[k] as usize, tri[(k + 1) % 3] as usize);
                let (ra, rb) = (shown[a].0, shown[b].0);
                if ra == rb {
                    continue;
                }
                crossing += 1;
                let step = 1.0 - share(a, rb) - share(b, ra);
                worst = worst.max(step);
            }
        }
    }
    println!("{crossing} edges between two rocks, the largest step {worst:.2}");
    assert!(crossing > 200, "only {crossing} edges cross a band");
    assert!(
        worst <= 0.75,
        "a band's edge steps {worst:.2} of the way in one edge"
    );
    assert_eq!(natural, 0, "natural ground blended");
}
