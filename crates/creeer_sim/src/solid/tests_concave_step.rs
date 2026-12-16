//! ADR-0118 prototype probes (ignored): resting step cost and scaling with hull count.

use super::tests_concave_hulls::{
    Group, SCENES, Stats, ball_vol, derive, excess, single, to_hulls, touching,
};
use super::tests_hulls::bored_blank;
use super::tests_sever_hulls::pocket;
use super::*;
use creeer_math::glam::DQuat;
use creeer_physics::world::hull::Hull;
use creeer_physics::world::shape::{Shape, StaticShape};
use creeer_physics::world::{Body, World};
use std::sync::Arc;
use std::time::Instant;

const DT: f64 = 1.0 / 60.0;

/// The blank (turned so its bore axis is up) and its chip(s) on a bench, hulls from `make`.
pub(super) fn scene(
    parts: &[SolidBody],
    make: &dyn Fn(&SolidBody, DVec3) -> Vec<Hull>,
) -> (World, Vec<usize>) {
    let mut world = World::new(DT);
    world.static_friction = 0.6;
    world.statics.push(StaticShape::Box {
        center: DVec3::new(0.0, -0.05, 0.0),
        rotation: DQuat::IDENTITY,
        half: DVec3::new(2.0, 0.05, 2.0),
    });
    let turn = DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let mut ids = Vec::new();
    for p in parts {
        let (mass, centroid, inertia) = p.mass_properties();
        let mut it = make(p, centroid).into_iter();
        let first = it.next().expect("hulls");
        let at = turn * centroid + DVec3::new(0.0, 0.2505, 0.0);
        let mut body = Body::rigid_with(Shape::Hull(Arc::new(first)), mass, inertia, at, DT);
        for h in it {
            body.shapes.push((0, Shape::Hull(Arc::new(h))));
        }
        body.structure.orientation[0] = turn;
        body.friction = 0.6;
        ids.push(world.add(body));
    }
    (world, ids)
}

fn run(label: &str, parts: &[SolidBody], make: &dyn Fn(&SolidBody, DVec3) -> Vec<Hull>) {
    let (n_hulls, _) = (
        parts
            .iter()
            .map(|p| make(p, DVec3::ZERO).len())
            .sum::<usize>(),
        0,
    );
    let mut best: Option<(f64, f64, f64)> = None;
    for _ in 0..9 {
        let (mut world, ids) = scene(parts, make);
        let mut ms = Vec::new();
        let mut spin = 0.0f64;
        let (mut det, mut pas) = (0.0f64, 0.0f64);
        for _ in 0..30 {
            let _ = creeer_physics::profile::take();
            let t = Instant::now();
            world.step();
            let pr = creeer_physics::profile::take();
            det = det.max(pr[0] as f64 / 1e6);
            pas = pas.max(pr[1] as f64 / 1e6);
            ms.push(t.elapsed().as_secs_f64() * 1e3);
            for &i in &ids {
                spin = spin.max(world.bodies[i].structure.angular_velocity[0].length());
            }
        }
        let worst = ms.iter().copied().fold(0.0, f64::max);
        ms.sort_by(|a, b| a.total_cmp(b));
        let row = (worst, ms[ms.len() / 2], spin);
        let _ = (det, pas);
        best = Some(best.map_or(row, |b| (b.0.min(row.0), b.1.min(row.1), b.2.max(row.2))));
    }
    let b = best.unwrap();
    eprintln!(
        "PROBE step {label}: hulls {n_hulls} worst {:.2} ms median {:.2} ms max spin {:.2} rad/s",
        b.0, b.1, b.2
    );
}

#[test]
#[ignore = "ADR-0118 prototype probe"]
fn concave_step_probe() {
    for (cx, cy, h) in SCENES {
        let mut blank = bored_blank();
        pocket(&mut blank, cx, cy, h);
        let parts = blank.components_with_law(None);
        run(
            &format!("base pocket {cx},{cy},{h}"),
            &parts,
            &|p, about| p.physics_hulls(about),
        );
        for tau in [0.001, 0.002] {
            run(
                &format!("concave tau {tau} pocket {cx},{cy},{h}"),
                &parts,
                &|p, about| {
                    let mut st = Stats { evals: 0 };
                    let g = derive(&p.cells(), ball_vol(tau), &mut st);
                    to_hulls(&p.cells(), &g, about)
                },
            );
        }
    }
}

#[test]
#[ignore = "ADR-0118 prototype probe"]
fn concave_pairs_probe() {
    let blank = bored_blank();
    let cells = blank.cells();
    let g: Vec<Group> = (0..cells.len()).map(|i| single(&cells, i)).collect();
    let mut es = Vec::new();
    for a in 0..g.len() {
        for b in a + 1..g.len() {
            if touching(&g[a], &g[b], 1e-6) {
                es.push((excess(&g[a], &g[b]).map_or(f64::NAN, |x| x.0), a, b));
            }
        }
    }
    es.sort_by(|x, y| x.0.total_cmp(&y.0));
    for (e, a, b) in es.iter().take(12) {
        eprintln!(
            "PROBE pair {a},{b} excess {e:.3e} vols {:.3e} {:.3e} verts {} {}",
            cells[*a].volume,
            cells[*b].volume,
            cells[*a].vertices.len(),
            cells[*b].vertices.len()
        );
    }
    let vols: Vec<f64> = cells.iter().map(|c| c.volume).collect();
    eprintln!(
        "PROBE cells vol min {:.3e} max {:.3e} total {:.4e}",
        vols.iter().copied().fold(f64::INFINITY, f64::min),
        vols.iter().copied().fold(0.0, f64::max),
        vols.iter().sum::<f64>()
    );
}

/// The bench blank with only its `k` bores nearest the centre.
pub(super) fn blank_with(k: usize) -> SolidBody {
    let mut block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.25, 0.25, 0.25),
            surface: FaceSurface::CutWood,
        },
        "oak",
        700.0,
        Some(DVec3::Z),
    );
    let ax = [-0.186, -0.124, -0.062, 0.0, 0.062, 0.124, 0.186];
    let mut spots: Vec<(f64, f64)> = ax
        .iter()
        .flat_map(|&y| ax.iter().map(move |&x| (x, y)))
        .collect();
    spots.sort_by(|a, b| (a.0 * a.0 + a.1 * a.1).total_cmp(&(b.0 * b.0 + b.1 * b.1)));
    for &(x, y) in spots.iter().take(k) {
        let _ = block.apply(SolidCut::Bore {
            point: DVec3::new(x, y, -0.28),
            axis: DVec3::Z,
            radius: 0.020,
            depth: 0.56,
            sides: 6,
            surface: FaceSurface::CutWood,
        });
    }
    block
}

#[test]
#[ignore = "ADR-0118 prototype probe"]
fn concave_scaling_probe() {
    for k in [0, 1, 5, 13, 25, 49] {
        let mut blank = blank_with(k);
        pocket(&mut blank, 0.15, -0.15, 0.06);
        let parts = blank.components_with_law(None);
        let cells: Vec<usize> = parts.iter().map(|p| p.cells().len()).collect();
        eprintln!("PROBE bores {k}: cells {cells:?}");
        run(&format!("base bores {k}"), &parts, &|p, a| {
            p.physics_hulls(a)
        });
        run(&format!("concave bores {k}"), &parts, &|p, a| {
            let mut st = Stats { evals: 0 };
            let g = derive(&p.cells(), ball_vol(0.001), &mut st);
            to_hulls(&p.cells(), &g, a)
        });
    }
}

#[test]
#[ignore = "ADR-0118 prototype probe"]
fn concave_ring_probe() {
    let mut blank = blank_with(0);
    pocket(&mut blank, 0.15, -0.15, 0.06);
    for p in blank.components_with_law(None) {
        let cells = p.cells();
        let g: Vec<Group> = (0..cells.len()).map(|i| single(&cells, i)).collect();
        let mut es = Vec::new();
        for a in 0..g.len() {
            for b in a + 1..g.len() {
                if touching(&g[a], &g[b], 1e-6) {
                    es.push((excess(&g[a], &g[b]).map_or(f64::NAN, |x| x.0), a, b));
                }
            }
        }
        es.sort_by(|x, y| x.0.total_cmp(&y.0));
        eprintln!(
            "PROBE ring cells {} touching pairs {}",
            cells.len(),
            es.len()
        );
        for (e, a, b) in es.iter().take(6) {
            eprintln!(
                "PROBE   pair {a},{b} excess {e:.3e} vols {:.3e} {:.3e}",
                cells[*a].volume, cells[*b].volume
            );
        }
    }
}
