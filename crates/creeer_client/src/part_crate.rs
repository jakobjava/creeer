//! A crate drawn as its boards (G2.11 L2): a hollow wooden block (the kit's load crate,
//! `PartMeshes::hollow`) is a box of sawn boards about a space, and is drawn so, each board a
//! sawn part of its own tone and grain (`art-style.md` §6: no two boards alike), all within the
//! block it is simulated as (§2). Boards run along the crate's length on its top, bottom and
//! long sides, across it on its ends, a few millimetres apart.

use crate::part_view::{Form, Thing};
use creeer_math::glam::DVec3;

/// A crate's boards: thick (m; the kit's crate is made of 22 mm boards, `data/kit.ron`), wide
/// as near this as fits its face in whole boards (m), and apart (m).
const THICK: f64 = 0.022;
const WIDE: f64 = 0.12;
const APART: f64 = 0.004;

/// The boards of `crate_` (a hollow block of `half` extents, in its own frame) into `out`.
pub fn boards(crate_: &Thing, half: DVec3, out: &mut Vec<Thing>) {
    let t = THICK.min(half.min_element());
    // A face of boards: its centre and the boards' half extents along the crate's axes, laid
    // side by side along axis `across` over `span` (m).
    let mut face = |centre: DVec3, size: DVec3, across: usize| {
        let span = 2.0 * size[across];
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few boards
        let n = ((span / WIDE).round() as u32).max(1);
        let pitch = span / f64::from(n);
        for k in 0..n {
            let mut at = centre;
            at[across] += -0.5 * span + pitch * (f64::from(k) + 0.5);
            let mut board = size;
            board[across] = (0.5 * (pitch - APART)).max(0.25 * pitch);
            let key = (crate_.key.wrapping_mul(97)).wrapping_add(out.len() as u64);
            out.push(Thing {
                centre: crate_.centre + crate_.turn * at,
                form: Form::Block(board),
                key,
                mass: 0.0,
                ..*crate_
            });
        }
    };
    let inner = DVec3::new(half.x - t, half.y - t, half.z - t);
    // Top and bottom: full length and width, boards along x side by side across z.
    for side in [1.0, -1.0] {
        let size = DVec3::new(half.x, 0.5 * t, half.z);
        face(DVec3::new(0.0, side * (half.y - 0.5 * t), 0.0), size, 2);
    }
    // The long sides: full length, between top and bottom, boards along x stacked up y.
    for side in [1.0, -1.0] {
        let size = DVec3::new(half.x, inner.y, 0.5 * t);
        face(DVec3::new(0.0, 0.0, side * (half.z - 0.5 * t)), size, 1);
    }
    // The ends: between the long sides and between top and bottom, boards along z stacked up y.
    for side in [1.0, -1.0] {
        let size = DVec3::new(0.5 * t, inner.y, inner.z);
        face(DVec3::new(side * (half.x - 0.5 * t), 0.0, 0.0), size, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part_view::Made;
    use creeer_math::glam::DQuat;

    /// The kit's load crate (800 × 500 × 500 mm): every board within the block, none crossing
    /// another, each its own; its faces closed but for the gaps between boards.
    #[test]
    fn a_crate_s_boards_stay_within_its_block() {
        let half = DVec3::new(0.4, 0.25, 0.25);
        let crate_ = Thing {
            centre: DVec3::new(1.0, 2.0, 3.0),
            turn: DQuat::from_rotation_y(0.7),
            form: Form::Block(half),
            made: Made::Colour([0xc8, 0xa1, 0x6a]),
            key: 5,
            age: (0.5, 0.0),
            mass: 18.0,
        };
        let mut out = Vec::new();
        boards(&crate_, half, &mut out);
        assert!((16..=40).contains(&out.len()), "{} boards", out.len());
        let back = crate_.turn.conjugate();
        let boxes: Vec<(DVec3, DVec3)> = (out.iter())
            .map(|b| {
                let Form::Block(h) = b.form else {
                    panic!("a board is a block")
                };
                assert_eq!(
                    (b.made, b.age, b.turn),
                    (crate_.made, crate_.age, crate_.turn)
                );
                (back * (b.centre - crate_.centre), h)
            })
            .collect();
        let mut volume = 0.0;
        for (k, &(c, h)) in boxes.iter().enumerate() {
            assert!(
                ((c.abs() + h) - half).max_element() < 1e-9,
                "board {k} sticks out"
            );
            assert!(h.min_element() > 0.005, "board {k} is {h}");
            volume += 8.0 * h.x * h.y * h.z;
            for &(d, g) in &boxes[k + 1..] {
                let overlap = (h + g) - (c - d).abs();
                assert!(overlap.min_element() < 1e-9, "boards cross");
            }
        }
        let keys: std::collections::BTreeSet<u64> = out.iter().map(|b| b.key).collect();
        assert_eq!(keys.len(), out.len(), "every board its own tone");
        // The six walls of 22 mm, less the gaps between boards (a few per cent).
        let walls = 8.0 * half.x * half.y * half.z
            - 8.0 * (half.x - THICK) * (half.y - THICK) * (half.z - THICK);
        assert!(
            (0.93 * walls..walls).contains(&volume),
            "{volume} of {walls}"
        );
    }
}
