//! Edge discovery between axles (coaxial, gear mesh, belt span) by grid
//! neighbours; crank-slider drives are discovered in `topology`.

use super::gear_link::MeasuredLink;
use super::gear_measure::MEASURED_MESH_TOL_M;
use super::topology::{COAXIAL_GAP_TOL, GEAR_AXIAL_TOL, GEAR_MESH_TOL, PARALLEL_DOT};
use super::topology_build::Edge;
use super::types::{BeltLink, MechId, MechKind, MechPart};
use creeer_math::glam::DVec3;
use creeer_mech::belt_capacity;
use std::collections::BTreeMap;
use std::f64::consts::PI;

/// Grid cell (m) for neighbour bucketing in `collect_edges`: larger than any
/// coupling's reach — coaxial centres at most ½(4+4)+0.1 = 4.1 m apart (axle lengths
/// validate to ≤ 4 m), gear centres at most (1+1)+0.135 m — so 27 neighbouring cells
/// always contain every candidate pair (mech #14).
pub(super) const CELL: f64 = 4.2;

// World positions sit within a planet radius (~6.4e6 m), so cell indices stay
// under ~2e6 — far inside i32; the cast cannot truncate at any reachable pose.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn cell_of(p: DVec3) -> (i32, i32, i32) {
    (
        (p.x / CELL).floor() as i32,
        (p.y / CELL).floor() as i32,
        (p.z / CELL).floor() as i32,
    )
}

/// Candidate ids near `pos` from a bucketed grid: ids greater than `after`, sorted.
fn neighbours(
    grid: &BTreeMap<(i32, i32, i32), Vec<MechId>>,
    pos: DVec3,
    after: MechId,
) -> Vec<MechId> {
    let (x, y, z) = cell_of(pos);
    let mut out = Vec::new();
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if let Some(ids) = grid.get(&(x + dx, y + dy, z + dz)) {
                    out.extend(ids.iter().copied().filter(|&id| id > after));
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Discovers coaxial couplings, gear meshes and belt spans. Returns the edges and how
/// many candidate pairs were actually compared (neighbour-bucketed, not all pairs).
pub(super) fn collect_edges(
    parts: &BTreeMap<MechId, MechPart>,
    belts: &BTreeMap<u32, BeltLink>,
    measured: &BTreeMap<MechId, MeasuredLink>,
    axles: &[MechId],
) -> (Vec<Edge>, usize) {
    let mut edges = Vec::new();
    let mut compared = 0usize;
    // 1) Coaxial axle couplings, axle against its grid neighbours only.
    let mut axle_grid: BTreeMap<(i32, i32, i32), Vec<MechId>> = BTreeMap::new();
    for &id in axles {
        axle_grid
            .entry(cell_of(parts[&id].world_pos))
            .or_default()
            .push(id);
    }
    for &a in axles {
        let pa = &parts[&a];
        for b in neighbours(&axle_grid, pa.world_pos, a) {
            compared += 1;
            let pb = &parts[&b];
            let (la, lb) = match (&pa.kind, &pb.kind) {
                (MechKind::Axle { length: la, .. }, MechKind::Axle { length: lb, .. }) => {
                    (*la, *lb)
                }
                _ => continue,
            };
            if !(la > 0.0 && lb > 0.0) {
                continue;
            }
            let dot = pa.world_axis.dot(pb.world_axis);
            if dot.abs() < PARALLEL_DOT {
                continue;
            }
            let diff = pb.world_pos - pa.world_pos;
            let along = diff.dot(pa.world_axis);
            let radial = (diff - pa.world_axis * along).length();
            let gap = along.abs() - 0.5 * (la + lb);
            if radial < 0.04 && gap.abs() <= COAXIAL_GAP_TOL {
                edges.push(Edge::Coaxial {
                    a: pa.id,
                    b: pb.id,
                    sign: dot.signum(),
                });
            }
        }
    }
    // 2) Parallel auto-meshing spur gears, gear against its grid neighbours only.
    let gears: Vec<&MechPart> = parts
        .values()
        .filter(|p| matches!(p.kind, MechKind::Gear { .. }))
        .collect();
    let mut gear_grid: BTreeMap<(i32, i32, i32), Vec<MechId>> = BTreeMap::new();
    for g in &gears {
        gear_grid
            .entry(cell_of(g.world_pos))
            .or_default()
            .push(g.id);
    }
    for ga in &gears {
        for bid in neighbours(&gear_grid, ga.world_pos, ga.id) {
            compared += 1;
            let gb = &parts[&bid];
            let (Some(aa), Some(ab)) = (ga.axle, gb.axle) else {
                continue;
            };
            if aa == ab {
                continue;
            }
            let (ra, ta, rb, tb) = match (&ga.kind, &gb.kind) {
                (
                    MechKind::Gear {
                        radius: ra,
                        teeth: ta,
                    },
                    MechKind::Gear {
                        radius: rb,
                        teeth: tb,
                    },
                ) => (*ra, *ta, *rb, *tb),
                _ => continue,
            };
            // A zero-tooth or negative-radius gear has no mesh ratio (mech #2).
            if ta == 0 || tb == 0 || !(ra > 0.0 && rb > 0.0) {
                continue;
            }
            let dot = ga.world_axis.dot(gb.world_axis);
            if dot.abs() < PARALLEL_DOT {
                continue;
            }
            let diff = gb.world_pos - ga.world_pos;
            let axial = diff.dot(ga.world_axis).abs();
            let radial = (diff - ga.world_axis * diff.dot(ga.world_axis)).length();
            // A measured gear's pitch is known to ~1 mm, so a mesh touching
            // one is judged to 2 mm; two kit gears keep the by-eye 35 mm.
            let tol = if measured.contains_key(&ga.id) || measured.contains_key(&gb.id) {
                MEASURED_MESH_TOL_M
            } else {
                GEAR_MESH_TOL
            };
            if axial <= GEAR_AXIAL_TOL && (radial - (ra + rb)).abs() <= tol {
                let ratio = -dot.signum() * f64::from(ta) / f64::from(tb);
                edges.push(Edge::Gear {
                    a: aa,
                    b: ab,
                    ratio,
                });
            }
        }
    }
    // 3) Explicit belt links between pulleys.
    for belt in belts.values() {
        let (Some(pa), Some(pb)) = (parts.get(&belt.a), parts.get(&belt.b)) else {
            continue;
        };
        let (Some(aa), Some(ab), ra, rb) = match (pa.axle, pb.axle, &pa.kind, &pb.kind) {
            (
                Some(aa),
                Some(ab),
                MechKind::Pulley { radius: ra },
                MechKind::Pulley { radius: rb },
            ) => (aa, ab, *ra, *rb),
            _ => continue,
        };
        if aa == ab
            || !(ra > 0.0 && rb > 0.0)
            || !belt.pretension.is_finite()
            || !belt.mu.is_finite()
        {
            continue;
        }
        // No belt loop exists between non-parallel pulleys (hosts may have turned since
        // the link was made); skip it rather than invent a ratio about crossed axes.
        if pa.world_axis.dot(pb.world_axis).abs() < PARALLEL_DOT {
            continue;
        }
        // The belt is a loop of fixed length: if the hosts have moved so its span no
        // longer fits (carried apart, or shoved together slack), it drives nothing
        // until the span fits again (mech #3).
        let needed = super::types::belt_loop_length((pb.world_pos - pa.world_pos).length(), ra, rb);
        if !belt.length.is_finite() || (needed - belt.length).abs() > 0.05 {
            continue;
        }
        let sign = if pa.world_axis.dot(pb.world_axis) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        // The capstan torque limit acts on node `a` (the first-clicked pulley), so it is
        // ΔT·r_a: ΔT itself is radius-independent given the pretension (mech #6).
        let cap = belt_capacity(belt.pretension, ra, PI, belt.mu);
        edges.push(Edge::Belt {
            belt_id: belt.id,
            a: aa,
            b: ab,
            ratio: sign * (ra / rb.max(1e-4)),
            capacity: cap,
        });
    }
    edges.extend(super::topology::discover_crank_edges(parts, &mut compared));
    (edges, compared)
}
