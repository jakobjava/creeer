//! What lies loose (ADR-0029): the same on every call, each found again by its id, as many per
//! square metre as the rules say (to Poisson's spread), sizes in fragmentation's law, lying on
//! the ground, nodules in their share, and an item of the rock's density.

use super::*;
use crate::items::kit::Densities;
use cells::{bracketed_surface, on_ground};
use creeer_terrain::Planet;

fn data() -> Data {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    Data::open(&root, &[]).unwrap()
}

fn terrain(data: &Data) -> Terrain {
    Terrain::new(Planet::load(data, "planets/home.ron").unwrap())
}

/// Land at a temperate latitude, as the spawn is.
fn land(terrain: &Terrain) -> DVec3 {
    let up = creeer_terrain::elevation::fibonacci_sphere(5000)
        .filter(|d| (0.5..0.7).contains(&d.y.abs()))
        .find(|&d| (300.0..1500.0).contains(&terrain.surface_height(d)))
        .unwrap();
    on_ground(terrain, up)
}

/// The cells about `p` and what lies in them, with their areas (m²) and ground rocks.
fn around(
    scatter: &Scatter,
    terrain: &Terrain,
    p: DVec3,
    r: f64,
) -> Vec<(f64, Vec<Loose>, Option<u16>)> {
    let radius = terrain.planet().radius;
    (scatter.cells_near(p, r).into_iter())
        .map(|cell| {
            let area = scatter.cells.area(cell, radius);
            let mid = scatter.cells.mid(cell).unwrap();
            let ground = on_ground(terrain, mid.direction());
            let rock = terrain.rock_at(ground - ground.normalize() * 0.3);
            (area, scatter.in_cell(terrain, cell), rock)
        })
        .collect()
}

/// Down the axis of a dug shaft (a post hole: capsule r 0.15 m, 1 m deep) the edited
/// density is the constant brush radius, so a fixed three Newton steps stop 0.45 m down,
/// floating mid-shaft. `on_ground` iterates to the surface instead: the shaft floor.
#[test]
fn on_ground_reaches_a_dug_shafts_floor() {
    use creeer_terrain::edits::{Brush, Edit};
    let data = data();
    let terrain = terrain(&data);
    let surface = land(&terrain);
    let up = surface.normalize();
    terrain.edit(Edit::Dig(Brush::Capsule {
        a: surface,
        b: surface - up * 1.0,
        radius: 0.15,
    }));
    let p = on_ground(&terrain, up);
    assert!(
        terrain.density(p).abs() < 1e-3,
        "density {} m at the shaft floor point",
        terrain.density(p)
    );
    assert!(
        ((surface - p).length() - 1.15).abs() < 0.01,
        "floor {} m below the surface, want 1.15",
        (surface - p).length()
    );
}

/// A capsule dug 10 m down (r 0.15 m) defeats the 30-step cap (30 x 0.15 m = 4.5 m of
/// travel): `on_ground` must still reach the shaft floor, 10.15 m below the surface.
#[test]
fn on_ground_reaches_a_deep_shafts_floor() {
    use creeer_terrain::edits::{Brush, Edit};
    let data = data();
    let terrain = terrain(&data);
    let surface = land(&terrain);
    let up = surface.normalize();
    terrain.edit(Edit::Dig(Brush::Capsule {
        a: surface,
        b: surface - up * 10.0,
        radius: 0.15,
    }));
    let p = on_ground(&terrain, up);
    assert!(
        terrain.density(p).abs() < 1e-3,
        "density {} m at the deep shaft floor point",
        terrain.density(p)
    );
    assert!(
        ((surface - p).length() - 10.15).abs() < 0.01,
        "floor {} m below the surface, want 10.15",
        (surface - p).length()
    );
}

/// A draw that converges on unedited ground within the first Newton steps must keep
/// returning the exact point it returned before the deep-shaft extension (bit-identical
/// deterministic generation, LAWS 10). The expected point was recorded on the base code
/// (5713d4e1) by printing `on_ground` for this direction; its density there is ~9e-12 m.
#[test]
fn on_ground_keeps_a_converged_shallow_point_bit_identical() {
    let data = data();
    let terrain = terrain(&data);
    let up = creeer_terrain::elevation::fibonacci_sphere(5000)
        .filter(|d| (0.5..0.7).contains(&d.y.abs()))
        .find(|&d| (300.0..1500.0).contains(&terrain.surface_height(d)))
        .unwrap();
    let p = on_ground(&terrain, up);
    assert_eq!(
        p,
        DVec3::new(222127.70589645617, 350472.31846207276, -280951.8005781192)
    );
}

/// The deep-shaft extension reads the density a bounded number of times. This replays
/// the capped march (30 readings, as `on_ground` makes them) to reach the same start
/// point, then counts the bracketed march's readings against the derived bound for
/// this shaft: from the capped point the floor is 5.65 m on, bracketed by doubling
/// steps of 0.15 m (6 readings: cumulatively 0.15, 0.45, 0.9, 2.1, 4.5, 9.3 m, the last
/// overshooting into the floor rock), then bisected inside the 4.8 m bracket to the
/// 1e-4 m tolerance (ceil(log2(4.8 / 1e-4)) = 16 readings) plus the closing midpoint.
#[test]
fn a_deep_shaft_costs_a_bounded_number_of_density_readings() {
    use creeer_terrain::edits::{Brush, Edit};
    use std::cell::Cell;
    let data = data();
    let terrain = terrain(&data);
    let surface = land(&terrain);
    let up = surface.normalize();
    terrain.edit(Edit::Dig(Brush::Capsule {
        a: surface,
        b: surface - up * 10.0,
        radius: 0.15,
    }));
    // The capped march, exactly as `on_ground` runs it, counting its readings.
    let readings = Cell::new(0usize);
    let mut p = up * (terrain.planet().radius + terrain.surface_height(up));
    for _ in 0..3 {
        readings.set(readings.get() + 1);
        p -= up * terrain.density(p);
    }
    for _ in 3..30 {
        readings.set(readings.get() + 1);
        let density = terrain.density(p);
        if density.abs() < 1e-4 {
            break;
        }
        p -= up * density;
    }
    assert_eq!(readings.get(), 30, "the capped march reads 30 times here");
    readings.set(readings.get() + 1);
    let start_density = terrain.density(p);
    let planet = terrain.planet();
    let max_travel =
        p.dot(up).abs() + planet.datum.equatorial_radius() + planet.elevation.max_height();
    let floor = bracketed_surface(
        |q| {
            readings.set(readings.get() + 1);
            terrain.density(q)
        },
        up,
        p,
        start_density,
        max_travel,
    )
    .unwrap();
    eprintln!("deep shaft density readings total = {}", readings.get());
    assert!(
        readings.get() <= 30 + 1 + 6 + 16 + 1,
        "{} readings, bound 54",
        readings.get()
    );
    assert!(terrain.density(floor).abs() < 1e-3);
    assert!(((surface - floor).length() - 10.15).abs() < 0.01);
}

#[test]
fn the_same_everywhere_and_each_found_by_its_id() {
    let data = data();
    let terrain = terrain(&data);
    let scatter = Scatter::from_data(&data, &terrain).unwrap();
    let p = land(&terrain);
    let cells = scatter.cells_near(p, 20.0);
    assert!(cells.len() > 10, "{}", cells.len());
    let mut count = 0;
    for &cell in &cells {
        let once = scatter.in_cell(&terrain, cell);
        assert_eq!(once, scatter.in_cell(&terrain, cell));
        for loose in &once {
            assert_eq!(scatter.find(&terrain, loose.id), Some(*loose));
            assert_eq!(scatter.cell_of(loose.centre), cell, "in its own cell");
        }
        count += once.len();
    }
    assert!(count > 0, "something lies about");
}

#[test]
fn stones_lie_on_the_ground_as_many_and_as_large_as_the_rules_say() {
    let data = data();
    let terrain = terrain(&data);
    let scatter = Scatter::from_data(&data, &terrain).unwrap();
    let p = land(&terrain);
    let (mut area, mut stones, mut sizes) = (0.0, 0usize, Vec::new());
    let soil = RockTable::from_data(&data).unwrap().rock("soil").unwrap();
    let rule = scatter.stones[usize::from(soil)].clone().unwrap();
    for (a, loose, ground) in around(&scatter, &terrain, p, 60.0) {
        // (The cells of soil ground: the spawn's.)
        if ground != Some(soil) {
            continue;
        }
        area += a;
        for l in &loose {
            let Lying::Stone { size, .. } = l.what else {
                continue;
            };
            stones += 1;
            sizes.push(size.x);
            // Its underside on the ground, within a centimetre.
            let bottom = l.centre - l.centre.normalize() * (size.z * 0.5);
            assert!(
                terrain.density(bottom).abs() < 0.01,
                "{}",
                terrain.density(bottom)
            );
            assert!(size.x >= size.y && size.y >= size.z);
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let (n, mean) = (stones as f64, rule.per_m2 * area);
    assert!(area > 5000.0, "{area} m² of soil");
    assert!(
        (n - mean).abs() < 4.0 * mean.sqrt(),
        "{n} stones, {mean} expected"
    );
    // Fragmentation's law: the share over twice the smallest, P(d > 2s) = (¼ − (s/L)²)/(1 − (s/L)²).
    let (s, l) = (scatter.smallest, rule.largest);
    let want = (0.25 - (s / l) * (s / l)) / (1.0 - (s / l) * (s / l));
    #[allow(clippy::cast_precision_loss)]
    let got = sizes.iter().filter(|&&d| d > 2.0 * s).count() as f64 / n;
    assert!(
        (got - want).abs() < 4.0 * (want * (1.0 - want) / n).sqrt(),
        "{got} against {want}"
    );
    assert!(sizes.iter().all(|&d| d >= s && d <= l));
}

#[test]
fn nodules_come_in_their_share() {
    let data = data();
    let terrain = terrain(&data);
    let mut scatter = Scatter::from_data(&data, &terrain).unwrap();
    let rocks = RockTable::from_data(&data).unwrap();
    let chert = rocks.rock("chert").unwrap();
    // As if every stone's host had chert in it, at a third.
    for rule in scatter.stones.iter_mut().flatten() {
        rule.nodules = vec![(chert, 1.0 / 3.0)];
    }
    let (mut all, mut nodules) = (0usize, 0usize);
    for (_, loose, _) in around(&scatter, &terrain, land(&terrain), 60.0) {
        for l in loose {
            if let Lying::Stone { rock, .. } = l.what {
                all += 1;
                nodules += usize::from(rock == chert);
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let (share, n) = (nodules as f64 / all as f64, all as f64);
    assert!(
        (share - 1.0 / 3.0).abs() < 4.0 * (2.0 / 9.0 / n).sqrt(),
        "{share} of {all}"
    );
}

#[test]
fn a_stone_picked_up_is_its_rock_at_its_density() {
    let data = data();
    let terrain = terrain(&data);
    let scatter = Scatter::from_data(&data, &terrain).unwrap();
    let (rocks, densities) = (
        RockTable::from_data(&data).unwrap(),
        Densities::from_data(&data).unwrap(),
    );
    let all: Vec<Loose> = (around(&scatter, &terrain, land(&terrain), 30.0).into_iter())
        .flat_map(|(_, l, _)| l)
        .collect();
    let stone = all
        .iter()
        .find(|l| matches!(l.what, Lying::Stone { .. }))
        .unwrap();
    let Lying::Stone { rock, size } = stone.what else {
        unreachable!()
    };
    let item = scatter.item(stone, &rocks, &densities).unwrap();
    let r = &rocks.rocks[usize::from(rock)];
    let volume = std::f64::consts::PI / 6.0 * size.x * size.y * size.z;
    assert!((item.mass() - r.density * volume).abs() < 1e-12 * item.mass());
    let branch = all.iter().find(|l| matches!(l.what, Lying::Branch { .. }));
    if let Some(b) = branch {
        assert!(scatter.item(b, &rocks, &densities).unwrap().mass() > 0.0);
    }
}

#[test]
fn the_cells_near_a_point_are_every_cell_within_reach() {
    let data = data();
    let terrain = terrain(&data);
    let scatter = Scatter::from_data(&data, &terrain).unwrap();
    // Near a face's middle (cells smallest there) and near its edge.
    for dir in [
        DVec3::new(1.0, 0.01, 0.02),
        DVec3::new(1.0, 0.98, 0.3),
        land(&terrain),
    ] {
        let p = on_ground(&terrain, dir.normalize());
        let near = scatter.cells_near(p, 40.0);
        let (east, north) = creeer_terrain::geology::deposits::tangent_frame(p.normalize());
        for a in -80..=80 {
            for b in -80..=80 {
                let off = (east * f64::from(a) + north * f64::from(b)) * 0.5;
                if off.length() > 39.0 {
                    continue;
                }
                let cell = scatter.cell_of(p + off);
                assert!(
                    near.contains(&cell),
                    "{cell:?} missed at {a}, {b} about {dir}"
                );
            }
        }
    }
}
