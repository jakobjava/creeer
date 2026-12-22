//! What a vessel in the fire holds to melt: its bulk, and any whole pieces
//! of matter that melts (an ingot, a broken casting). A piece keeps its shape
//! until the bed burns; then it is part of the one charge the fire heats,
//! as grains of its own size (ADR-0127). Pieces carry no temperature of
//! their own, so they go in at the air's.

use super::hot_site_discover::{Discovered, Vessel, charge_bulk};
use super::*;
use creeer_sim::heat_state::AMBIENT_K;
use creeer_sim::items::casting::merge_pour;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::{Bulk, Item};

/// `item` as grains to melt, if it is one solid piece of matter that melts.
fn melts(item: &Item, densities: &Densities) -> Option<Bulk> {
    let Item::Piece(piece, _) = item else {
        return None;
    };
    if piece.wall > 0.0 {
        return None;
    }
    let row = densities.material(&piece.material)?;
    row.melting?;
    let [_, _, thinnest] = piece.form.extents();
    Some(Bulk::of(row, piece.mass(), AMBIENT_K).with_grain(thinnest))
}

/// The charge in `inside`, and whether whole pieces are part of it.
pub(super) fn charge_in(inside: &[Item], densities: &Densities) -> Option<(Bulk, bool)> {
    let mut pool = charge_bulk(inside).cloned().map(LiquidPool::from_bulk);
    let mut pieces = false;
    for piece in inside.iter().filter_map(|i| melts(i, densities)) {
        pieces = true;
        let piece = LiquidPool::from_bulk(piece);
        match &mut pool {
            None => pool = Some(piece),
            Some(p) => {
                if !merge_pour(p, &piece, densities.materials(), densities.alloys()) {
                    p.bulk_mut().merge(piece.bulk());
                }
            }
        }
    }
    Some((pool?.into_bulk(), pieces))
}

impl ServerWorld {
    /// Vessels whose charge is whole pieces: on a burning bed the pieces
    /// become that charge, on a cold one they are left as they are.
    pub(super) fn take_up_pieces(&mut self, discs: &mut [Discovered], densities: &Densities) {
        for d in discs {
            if !d.vessel.as_ref().is_some_and(|v| v.pieces) {
                continue;
            }
            let burning = (self.hot.entries.iter()).any(|e| e.bed == d.bed && !e.site.sleeping());
            if !burning {
                d.vessel = None;
                continue;
            }
            let Some(Vessel {
                crucible, charge, ..
            }) = &d.vessel
            else {
                continue;
            };
            if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(crucible) {
                inside.retain(|i| !matches!(i, Item::Bulk(_)) && melts(i, densities).is_none());
                inside.push(Item::Bulk(charge.clone()));
            }
        }
    }
}
