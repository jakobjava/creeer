//! Phase 4 hand breakdown tests (G3.1): rip-kerfing a debarked spruce beam into boards, chamfering a
//! square billet's four corners toward a round shaft, and marking before rip-kerfing so layout marks on
//! the uncut side survive severance. Every interaction runs through streamed `Command::DragAim` strokes
//! on real solids (LAWS 3, 5, 6, 7, 12).

use super::drag_tests::{hold, ledger, recipe_item, stream_release, stream_tick, world_at};
use super::trees_tests::{axehand, put, wait};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Target;
use creeer_physics::world::shape::Shape;
use creeer_sim::chamber::form::measure_board;
use creeer_sim::solid::{FaceSurface, MARK_CHALK, MARK_LINE, SolidBase, SolidBody};

/// Stages a debarked spruce solid resting on two sawhorse-style supports under
/// its ends (`±support_x`), returning `(world, ada, id, east, up)`.
fn supported_beam(
    half: DVec3,
    support_x: f64,
    clamped: bool,
) -> (ServerWorld, EntityId, EntityId, DVec3, DVec3) {
    let (mut w, ada, _t, _tree, east) = axehand();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half,
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        420.0,
        Some(DVec3::X),
    );
    let spot = w.ground_under(feet + east * 0.55);
    let turn = DQuat::from_rotation_arc(DVec3::Z, up);
    let east_w = (turn * DVec3::X).normalize();
    let height = 0.08;
    for sx in [-support_x, support_x] {
        let mut trestle = Body::rigid(
            Shape::Box {
                half: DVec3::new(0.05, 0.06, 0.14),
            },
            500.0,
            spot + east_w * sx + up * (height - half.z - 0.06),
            DT,
        );
        trestle.structure.orientation[0] = DQuat::from_rotation_arc(DVec3::Y, up);
        trestle
            .structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
        w.add_body(trestle, None);
    }
    let body =
        super::solids::body_for_solid(&solid, spot + up * height, turn, w.items.densities.as_ref())
            .expect("beam body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    if clamped && let Some(idx) = w.index(id) {
        w.world.bodies[idx]
            .structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
    }
    wait(&mut w, ada, 40);
    let beside = w.ground_under(spot - east * 0.45);
    put(&mut w, ada, beside);
    wait(&mut w, ada, 10);
    (w, ada, id, east, up)
}

fn cut_wood_area(solid: &SolidBody) -> f64 {
    let mut area = 0.0;
    for cell in solid.cells().iter() {
        for (i, f) in cell.faces.iter().enumerate() {
            if f.surface == FaceSurface::CutWood {
                area += cell.face_area(i);
            }
        }
    }
    area
}

/// `(inradius, r_mean, r_max)` about the cross-section bounds centre `(cy, cz)`.
fn section_roundness(solid: &SolidBody) -> (f64, f64, f64) {
    let (lo, hi) = solid.bounds().expect("bounds");
    let (cy, cz) = (0.5 * (lo.y + hi.y), 0.5 * (lo.z + hi.z));
    let inradius = 0.5 * (hi.y - lo.y).min(hi.z - lo.z);
    let (mut r_max, mut sum, mut count) = (0.0_f64, 0.0_f64, 0usize);
    for cell in solid.cells().iter() {
        for v in &cell.vertices {
            let (dy, dz) = (v.y - cy, v.z - cz);
            let r = (dy * dy + dz * dz).sqrt();
            r_max = r_max.max(r);
            sum += r;
            count += 1;
        }
    }
    let r_mean = if count > 0 { sum / count as f64 } else { 0.0 };
    (inradius, r_mean, r_max)
}

fn stream_world_tick(w: &mut ServerWorld, ada: EntityId, body: EntityId, at: DVec3) {
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::DragAim {
            target: Target {
                body: Some(body),
                at,
                seen: now,
            },
            held: true,
        },
        Some(ada),
    )
    .unwrap_or_else(|why| panic!("streamed aim refused ({why})"));
    w.steer(ada, &AvatarInput::default());
    w.step();
    if let Some(idx) = w.index(body) {
        w.world.bodies[idx]
            .structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
    }
}

fn rip_until_sever(
    w: &mut ServerWorld,
    ada: EntityId,
    beam: EntityId,
    half_x: f64,
    half_z: f64,
    y: f64,
    max_ticks: usize,
) -> (bool, usize, f64) {
    let step = 0.015;
    let sweep = (half_x - 0.04).max(0.08);
    let (mut x, mut dir, mut ticks, mut energy) = (-sweep, 1.0, 0usize, 0.0);
    stream_tick(w, ada, beam, DVec3::new(x, y, half_z));
    ticks += 1;
    while ticks < max_ticks && w.solids.bodies.contains_key(&beam) {
        x += dir * step;
        if x >= sweep {
            x = sweep;
            dir = -1.0;
        } else if x <= -sweep {
            x = -sweep;
            dir = 1.0;
        }
        stream_tick(w, ada, beam, DVec3::new(x, y, half_z));
        ticks += 1;
        energy += creeer_sim::carry::STRENGTH * step;
    }
    stream_release(w, ada);
    (!w.solids.bodies.contains_key(&beam), ticks, energy)
}

#[test]
fn rip_kerf_parts_bare_spruce_beam_into_two_boards() {
    // 0.56 x 0.08 x 0.13 m spruce beam on supports at ±0.18 m -> two boards
    // ~0.56 x 0.13 x 0.039 m (thick/width ≈ 0.30 <= 0.35 for measure_board).
    let half = DVec3::new(0.28, 0.04, 0.065);
    let (mut w, ada, beam, _east, _up) = supported_beam(half, 0.18, true);
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("bow_saw"));
    let (severed, ticks, energy_j) = rip_until_sever(&mut w, ada, beam, half.x, half.z, 0.0, 120);
    assert!(severed, "rip kerf severed the beam in {ticks} ticks");

    let (solids1, dust1) = ledger(&w, "spruce_c24");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass conservation violated: rel {rel}");
    let dust_added = dust1 - dust0;
    assert!(dust_added > 0.0, "sawdust was laid: {dust_added} kg");

    let pieces: Vec<(EntityId, SolidBody)> = w
        .solids
        .bodies
        .iter()
        .filter(|(_, s)| s.material == "spruce_c24")
        .map(|(&id, s)| (id, s.clone()))
        .collect();
    assert_eq!(pieces.len(), 2, "rip kerf parted beam into 2 boards");
    let mut boards_measured = 0usize;
    for (id, solid) in &pieces {
        assert!(w.index(*id).is_some(), "board {id:?} has a physics body");
        assert!(cut_wood_area(solid) >= 0.05, "flat CutWood faces present");
        if let Some(m) = measure_board(solid) {
            boards_measured += 1;
            eprintln!(
                "rip board {id:?}: len={:.3}m thick={:.3}m mass={:.3}kg",
                m.board_length_m,
                m.thickness_m,
                solid.mass()
            );
        }
    }
    eprintln!(
        "phase4 rip: ticks={ticks} energy_est={energy_j:.1}J dust={dust_added:.4}kg removed_m3={:.6} boards={boards_measured}/2",
        dust_added / 420.0
    );
    assert_eq!(boards_measured, 2, "both boards pass measure_board");
}

#[test]
#[ignore = "passed by a fault mended in ADR-0158; a shaving rounds corners now (corner_shaving_tests, ADR-0160)"]
fn wedge_drag_chamfers_square_billet_corners_toward_round() {
    // 0.20 x 0.10 x 0.10 m square spruce billet on supports.
    let half = DVec3::new(0.10, 0.05, 0.05);
    let (mut w, ada, billet, east, _up) = supported_beam(half, 0.07, true);
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    let (r_in0, r_mean0, r_max0) = section_roundness(&w.solids.bodies[&billet]);
    assert!(
        (r_max0 - 0.05 * std::f64::consts::SQRT_2).abs() < 1e-4,
        "starts as a square billet: r_max={r_max0}"
    );
    hold(&mut w, ada, recipe_item("spokeshave"));

    let mut current = billet;
    let mut total_ticks = 0usize;
    let base_turn = w.piece_world_pose(current).expect("billet pose").1;
    let corners: &[(f64, f64)] = &[(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    let re_target = |w: &ServerWorld, cur: &mut EntityId| {
        if !w.solids.bodies.contains_key(cur)
            && let Some((&id, _)) = w
                .solids
                .bodies
                .iter()
                .filter(|(_, s)| s.material == "spruce_c24")
                .max_by(|(_, a), (_, b)| a.mass().total_cmp(&b.mass()))
        {
            *cur = id;
        }
    };
    for &(sy, sz) in corners {
        re_target(&w, &mut current);
        // Turn the billet so the active ridge points up toward the worker.
        let apex_turn =
            base_turn * DQuat::from_rotation_arc(DVec3::new(0.0, sy, sz).normalize(), DVec3::Z);
        if let Some(idx) = w.index(current) {
            w.world.bodies[idx].structure.orientation[0] = apex_turn.normalize();
            w.world.bodies[idx].structure.angular_velocity[0] = DVec3::ZERO;
            w.world.bodies[idx].structure.velocity[0] = DVec3::ZERO;
        }
        let (pos, _) = w.piece_world_pose(current).expect("billet pose");
        let feet = w.ground_under(pos - east * 0.45);
        put(&mut w, ada, feet);
        wait(&mut w, ada, 10);
        let (lo0, hi0) = w.solids.bodies[&current].bounds().expect("bounds");
        let face_y = if sy > 0.0 { hi0.y } else { lo0.y };
        let face_z = if sz > 0.0 { hi0.z } else { lo0.z };
        let steps = 20i32;
        for xi in 0..=steps {
            re_target(&w, &mut current);
            let x = lo0.x + (hi0.x - lo0.x) * (xi as f64 / steps as f64);
            let p_in = DVec3::new(x, face_y - sy * 0.0055, face_z);
            let p_edge = DVec3::new(x, face_y - sy * 0.0005, face_z);
            for p in [p_in, p_edge, p_in, p_edge] {
                re_target(&w, &mut current);
                let wp = world_at(&w, current, p);
                stream_world_tick(&mut w, ada, current, wp);
                total_ticks += 1;
            }
            stream_release(&mut w, ada);
        }
    }

    let (solids1, dust1) = ledger(&w, "spruce_c24");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass conservation violated: rel {rel}");
    assert!(solids1 < solids0, "wedge drag removed corner wood");
    re_target(&w, &mut current);
    let solid_now = &w.solids.bodies[&current];
    let (r_in1, r_mean1, r_max1) = section_roundness(solid_now);
    eprintln!(
        "phase4 shave: ticks={total_ticks} r_in={r_in0:.4}->{r_in1:.4} r_mean={r_mean0:.4}->{r_mean1:.4} r_max={r_max0:.4}->{r_max1:.4} removed={:.4}kg pieces={} cells={}",
        solids0 - solids1,
        w.solids.bodies.len(),
        solid_now.cells().len()
    );
    assert!(
        r_mean1 < r_mean0 - 2e-3,
        "average radius moved inward: {r_mean0:.4} -> {r_mean1:.4} m"
    );
    assert!(
        r_max1 < r_max0 - 1e-3,
        "corner radius reduced toward round: {r_max0:.4} -> {r_max1:.4} m"
    );
}

#[test]
fn probe_long_beam_rip_beyond_blade_length() {
    // 0.90 m beam (> 0.607 m bow saw blade) checks kerf continuity past one length.
    let half = DVec3::new(0.45, 0.04, 0.065);
    let (mut w, ada, beam, _east, _up) = supported_beam(half, 0.30, true);
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("bow_saw"));
    let (severed, ticks, energy_j) = rip_until_sever(&mut w, ada, beam, half.x, half.z, 0.0, 200);
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    eprintln!(
        "phase4 long rip (0.90m): severed={severed} ticks={ticks} energy_est={energy_j:.1}J dust={:.4}kg pieces={} rel={rel:.2e}",
        dust1 - dust0,
        w.solids.bodies.len()
    );
    assert!(rel < 1e-9, "mass conservation violated: rel {rel}");
    assert!(severed, "0.90m beam severed in {ticks} ticks");
}

#[test]
fn marked_beam_rip_kerf_prunes_kerf_line_and_keeps_offset_mark() {
    let half = DVec3::new(0.28, 0.04, 0.065);
    let (mut w, ada, beam, _east, _up) = supported_beam(half, 0.18, true);
    let (solids0, dust0) = ledger(&w, "spruce_c24");

    // Lay a chalk mark along y = 0 (pack data has no chalk row yet, so reuse
    // the scribe frame with MARK_CHALK) and an offset scribe line at y = +0.022.
    let mut chalk = recipe_item("scribe");
    if let creeer_sim::items::Item::Made(ref mut made) = chalk
        && let Some(part) = made.parts.iter_mut().find(|p| p.piece.working.is_some())
    {
        part.piece.working = Some(creeer_sim::items::WorkingEnd::Point {
            tip: 0.002,
            mark: Some(MARK_CHALK),
        });
    }
    hold(&mut w, ada, chalk);
    for i in 0..=20 {
        stream_tick(
            &mut w,
            ada,
            beam,
            DVec3::new(-0.20 + i as f64 * 0.02, 0.0, half.z),
        );
    }
    stream_release(&mut w, ada);
    hold(&mut w, ada, recipe_item("scribe"));
    for i in 0..=20 {
        stream_tick(
            &mut w,
            ada,
            beam,
            DVec3::new(-0.20 + i as f64 * 0.02, 0.022, half.z),
        );
    }
    stream_release(&mut w, ada);

    let (solids_marked, dust_marked) = ledger(&w, "spruce_c24");
    assert!(
        (solids_marked - solids0).abs() < 1e-12 && (dust_marked - dust0).abs() < 1e-12,
        "marking removed no matter"
    );
    let marks_before = w.solids.bodies[&beam].marks.clone();
    assert!(
        marks_before.iter().any(|m| m.style == MARK_CHALK)
            && marks_before.iter().any(|m| m.style == MARK_LINE),
        "both chalk and scribe marks laid: {marks_before:?}"
    );

    hold(&mut w, ada, recipe_item("bow_saw"));
    let (severed, ticks, _energy) = rip_until_sever(&mut w, ada, beam, half.x, half.z, 0.0, 120);
    assert!(
        severed,
        "rip kerf along chalk line severed in {ticks} ticks"
    );
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass conservation violated: rel {rel}");

    let (mut kept_offset, mut kept_chalk) = (0usize, 0usize);
    for solid in w.solids.bodies.values() {
        for m in &solid.marks {
            match m.style {
                MARK_LINE => {
                    kept_offset += 1;
                    let mid = m.midpoint();
                    assert!(
                        solid
                            .raycast(mid + DVec3::Z * 0.05, DVec3::NEG_Z, 0.1)
                            .is_some()
                            || solid.cells().iter().any(|c| c
                                .faces
                                .iter()
                                .all(|f| f.normal.dot(mid) <= f.offset + 1e-5)),
                        "surviving mark sits on its severed board: {m:?}"
                    );
                }
                MARK_CHALK => kept_chalk += 1,
                _ => {}
            }
        }
    }
    eprintln!(
        "phase4 marked rip: ticks={ticks} marks_before={} kept_offset={kept_offset} kept_chalk={kept_chalk}",
        marks_before.len()
    );
    assert_eq!(kept_chalk, 0, "chalk mark inside kerf was pruned");
    assert!(kept_offset >= 1, "offset mark survived on uncut board");
}
#[path = "corner_shaving_tests.rs"]
mod corner_shaving;
