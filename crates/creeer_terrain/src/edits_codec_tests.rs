//! Decoding and indexing bounds for the edit log (split out for the 400-line limit).

use crate::edits::{Brush, Edit, Edits};
use creeer_math::glam::DVec3;

/// A saved log naming a brush no tool makes (a 1e9 m sphere, or a capsule 1e9 m long) is
/// refused at decode, promptly: indexing it would enumerate ~10^14 cells and hang the
/// process before any caller could apply its own size check.
#[test]
fn a_saved_edit_log_with_an_absurd_brush_is_refused() {
    let mut one = Edits::default();
    one.push(Edit::Dig(Brush::Sphere {
        center: DVec3::new(1.0, 2.0, 3.0),
        radius: 1.0,
    }));
    let mut bytes = one.to_bytes();
    // Header (20) + tag (1) + rock (2) + centre (24): the radius float.
    bytes[47..55].copy_from_slice(&1e9_f64.to_le_bytes());
    assert!(
        Edits::from_bytes(&bytes).is_err(),
        "a 1e9 m sphere must be refused, not indexed"
    );
    let mut tunnel = Edits::default();
    tunnel.push(Edit::Dig(Brush::Capsule {
        a: DVec3::ZERO,
        b: DVec3::new(1.0, 0.0, 0.0),
        radius: 1.0,
    }));
    let mut bytes = tunnel.to_bytes();
    // Header (20) + tag (1) + rock (2) + a (24): b.x.
    bytes[47..55].copy_from_slice(&1e9_f64.to_le_bytes());
    assert!(
        Edits::from_bytes(&bytes).is_err(),
        "a 1e9 m capsule must be refused, not indexed"
    );
}

/// A brush spanning too many index cells to enumerate (here radius 300 m, ~37^3 cells) is
/// kept on the always-scanned list instead: indexing it returns at once, and it still
/// applies in log order among the indexed edits around it.
#[test]
fn a_brush_too_wide_to_index_still_applies_in_order() {
    let p = DVec3::new(1.0e5, 2.0e5, 3.0e5);
    let mut edits = Edits::default();
    edits.push(Edit::Dig(Brush::Sphere {
        center: p,
        radius: 1.0,
    }));
    edits.push(Edit::Fill(
        Brush::Sphere {
            center: p,
            radius: 300.0,
        },
        5,
    ));
    // Inside the small dig but also inside the later fill: the fill wins (later edit).
    assert!(
        edits.density(p, -1.0) < 0.0,
        "the wide fill applies after the dig"
    );
    assert_eq!(Edits::material(edits.log(), p, 0.0), Some(5));
    edits.push(Edit::Dig(Brush::Sphere {
        center: p,
        radius: 2.0,
    }));
    assert!(
        edits.density(p, -1.0) > 0.0,
        "a later dig overrides the wide fill"
    );
    // Replacing the wide edit with a small one re-indexes it in place.
    edits.replace(
        1,
        Edit::Fill(
            Brush::Sphere {
                center: p + DVec3::X * 100.0,
                radius: 1.0,
            },
            6,
        ),
    );
    assert_eq!(Edits::material(edits.log(), p, 0.0), None);
    assert_eq!(
        Edits::material(edits.log(), p + DVec3::X * 100.0, 0.0),
        Some(6)
    );
}
