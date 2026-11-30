//! The footbridge's deck built at the bridge site with the Option 1 kinematic builder
//! (`creeer_client --build-play deck <dir>`):
//! - Pick up each 3 m stringer (`G`) → Right Click near bank (Point A) → aim across to far bank
//!   (2-click span translucent preview) → Left Click places it cleanly on edge across both banks!
//! - Pick up each deck board (`G`) → aim at middle stringer (1-click surface preview, auto-aligned
//!   square across the stringers!) → Left Click places it flat!
//! - Aim at the glowing gold crossing markers → press `J` to drive real Eurocode 5 nails!

use crate::bindings::Input;
use crate::build_play::Player;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_server::world::site::{BridgeSite, OUT, WIDTH};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

const STRINGERS: [f64; 3] = [0.0, -0.4, 0.4];
const SHORT_OF_RIM: f64 = 0.65;
const BOARDS: usize = 4;
const FIRST_BOARD: f64 = OUT - 1.35;
const BOARD_EVERY: f64 = 0.25;
const STRINGER_H: f64 = 0.15;
const BOARD_H: f64 = 0.05;

fn now(p: &Player, id: EntityId) -> DVec3 {
    let c = &p.view.session.connection;
    c.poses().get(&id).map_or(DVec3::ZERO, |pose| pose.position)
}

fn look(p: &mut Player, at: DVec3, seconds: f64) {
    p.look = at;
    p.play(seconds, DVec3::ZERO);
}

fn take_at(p: &mut Player, at: DVec3) {
    look(p, at, 0.25);
    p.key(KeyCode::KeyG);
    p.play(0.25, DVec3::ZERO);
}

/// Plays the bridge deck build using Option 1 (2-click span + surface place + crossing markers).
///
/// # Errors
/// If a step cannot be played or a frame saved.
pub(crate) fn deck(p: &mut Player, site: &BridgeSite) -> Result<(), String> {
    let start = p.me();
    let up = p.up();
    let at = |p: &Player, e: f64, n: f64| p.ground_at(start, e, n);
    let rim = OUT - 0.5 * WIDTH;

    look(p, at(p, OUT, 0.0), 0.4);
    p.shot("the-site")?;

    // 1. Lay all 3 stringers with 2-Click Span (Right Click Point A -> Left Click Point B).
    let stringers: Vec<EntityId> = (0..3).filter_map(|k| site.item("stringer", k)).collect();
    for (k, (id, y)) in stringers.iter().zip(STRINGERS).enumerate() {
        let lies = now(p, *id);
        p.walk_to(lies - p.north * 1.1, 0.3, 3.5);
        take_at(p, lies);
        p.walk_to(at(p, rim - SHORT_OF_RIM, y), 0.15, 3.5);
        let near_bank = at(p, OUT - 1.4, y);
        let far_bank = at(p, OUT + 1.4, y);
        look(p, near_bank, 0.25);
        if k == 0 {
            p.shot("stringer1-surface-preview")?;
        }
        // Right Click pins Point A on near bank.
        p.press(Input::Mouse(MouseButton::Right));
        look(p, far_bank, 0.25);
        if k == 0 {
            p.shot("stringer1-span-preview")?;
        }
        // Left Click places the real physical stringer across both banks!
        p.press(Input::Mouse(MouseButton::Left));
        p.play(0.35, DVec3::ZERO);
    }
    look(p, at(p, OUT, 0.0), 0.5);
    p.shot("the-stringers")?;

    // 2. Lay deck boards with 1-Click Surface Place (auto-aligned square across the stringers!)
    //    and nail at every glowing crossing marker with J.
    let bank_ref = at(p, OUT - 1.4, 0.0);
    let (east, north) = (p.east, p.north);
    let deck_at = |e: f64, n: f64| bank_ref + east * (e - (OUT - 1.4)) + north * n;
    let boards: Vec<EntityId> = (0..BOARDS)
        .filter_map(|k| site.item("deck board", 11 - k))
        .collect();
    for (k, id) in boards.iter().enumerate() {
        let lies = now(p, *id);
        p.walk_to(lies + p.east * 0.8, 0.25, 3.5);
        take_at(p, lies);
        #[allow(clippy::cast_precision_loss)]
        let x = FIRST_BOARD + BOARD_EVERY * k as f64;
        let stand = (x - 0.85).min(rim - SHORT_OF_RIM);
        p.walk_to(at(p, stand, 0.0), 0.15, 3.5);
        let mid_top = deck_at(x, 0.0) + up * STRINGER_H;
        look(p, mid_top, 0.25);
        if k == 0 {
            p.shot("board1-surface-preview")?;
        }
        p.press(Input::Mouse(MouseButton::Left));
        p.play(0.35, DVec3::ZERO);
        if k == 0 {
            p.shot("board1-placed-crossings")?;
        }
        // Drive 1 nail at each of the 3 stringer crossings.
        for y in STRINGERS {
            let crossing = deck_at(x, y) + up * (STRINGER_H + BOARD_H);
            look(p, crossing, 0.2);
            p.key(KeyCode::KeyJ);
            p.play(2.3, DVec3::ZERO);
        }
    }

    look(p, deck_at(OUT - 0.6, 0.0) + up * STRINGER_H, 0.5);
    p.shot("the-deck")?;
    p.walk_to(at(p, rim - 1.2, -2.5), 0.3, 3.5);
    look(p, deck_at(OUT - 0.5, 0.0) + up * 0.2, 0.5);
    p.shot("the-deck-from-the-side")
}
