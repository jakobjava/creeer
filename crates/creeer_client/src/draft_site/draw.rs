//! Chalk-guide line drawing for a staked folio (split from draft_site for the file-length limit).

use creeer_building::draft::WorldSlot;
use creeer_math::Frame64;
use creeer_math::glam::DVec3;
use creeer_render::DebugLines;

pub(super) fn draw_origin_axes(lines: &mut DebugLines, origin: Frame64) {
    let p = origin.position;
    lines.line(
        p,
        p + origin.rotation * DVec3::X * 0.35,
        [0.85, 0.32, 0.28, 0.9],
    );
    lines.line(
        p,
        p + origin.rotation * DVec3::Y * 0.35,
        [0.32, 0.78, 0.38, 0.9],
    );
    lines.line(
        p,
        p + origin.rotation * DVec3::Z * 0.35,
        [0.30, 0.55, 0.90, 0.9],
    );
}

pub(super) fn draw_slot_wireframe(lines: &mut DebugLines, slot: &WorldSlot, color: [f32; 4]) {
    let c = slot.corners();
    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, b) in EDGES {
        lines.line(c[a], c[b], color);
    }
}
