//! One board (docs/milestones/one-board-plan.md): the settled bench cleared of everything but a
//! spruce board, its end out past the bench's, a saw, a marking point and a knife beside it, for
//! `creeer_client --board`; or a wide blank to cut a drawn part from, for `--drawing` (ADR-0148).
//! Staging only, as `woodworking.rs`: ordinary matter, nothing held.

use super::cog::{CogSite, cog_world};
use super::cut_cog;
use super::shaft_stand::{self, Stand};
use crate::ServerWorld;
use crate::world::sawmill_preview::stage::{frame_quat, solid_at, solid_box, tool_item};
use creeer_building::bench::{TOP_HEIGHT, TOP_WIDTH};
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_sim::solid::{FaceSurface, SolidBody};
use creeer_terrain::Terrain;
use std::sync::Arc;

/// The board's size (m: along the bench, up, across it) and its middle over the bench.
pub const BOARD: DVec3 = DVec3::new(0.70, 0.022, 0.12);
pub const MIDDLE: (f64, f64) = (0.47, -0.16);

/// The blank's size, sawn off a wide plank, and its middle.
pub const BLANK: DVec3 = DVec3::new(0.32, 0.022, 0.32);
pub const BLANK_MIDDLE: (f64, f64) = (0.28, -0.08);

/// Where the vice's middle is along the bench's front edge (clear of its legs), to stand the blank in
/// (ADR-0149).
pub const VICE_AT: f64 = 0.10;

/// Where the brace lies (its handle's middle).
const BRACE_AT: (f64, f64) = (0.38, 0.27);

/// Where the things are.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardSite {
    pub cog: CogSite,
    pub board: EntityId,
    pub tools: Vec<EntityId>,
    /// The vice's jaw, on the bench a blank lies on.
    pub vice: Option<EntityId>,
    /// The stand with a shaft beside that bench (ADR-0166).
    pub stand: Option<Stand>,
}

/// The bench with one board on it, settled.
pub fn board_world(terrain: Arc<Terrain>) -> (ServerWorld, BoardSite) {
    bench_with(terrain, Piece::Sawn(BOARD), MIDDLE)
}

/// The bench with a blank to cut a part from on it, settled.
pub fn blank_world(terrain: Arc<Terrain>) -> (ServerWorld, BoardSite) {
    furnished(bench_with(terrain, Piece::Sawn(BLANK), BLANK_MIDDLE))
}

/// That bench with the stand for what is cut from the blank beside it (ADR-0166): `--drawing`.
pub fn drawing_world(terrain: Arc<Terrain>) -> (ServerWorld, BoardSite) {
    with_stand(blank_world(terrain))
}

/// The same bench with a cog on it instead, sawn out of that blank by hand and bored, to put on the
/// shaft beside it (ADR-0166).
pub fn cut_cog_world(terrain: Arc<Terrain>) -> (ServerWorld, BoardSite) {
    let cog = cut_cog::cut_cog(&cut_cog::TWELVE, 1, cut_cog::Bored::Bites);
    let piece = Piece::Cut(Box::new(cog));
    with_stand(furnished(bench_with(terrain, piece, BLANK_MIDDLE)))
}

/// With the stand with a shaft beside the bench, settled.
fn with_stand((mut w, mut site): (ServerWorld, BoardSite)) -> (ServerWorld, BoardSite) {
    site.stand = Some(shaft_stand::set_up(&mut w, &site.cog).expect("a stand"));
    for _ in 0..90 {
        w.step();
    }
    (w, site)
}

/// What lies on the bench: sawn to a size, or cut to a shape already, flat on its broad side (z).
enum Piece {
    Sawn(DVec3),
    Cut(Box<SolidBody>),
}

/// That bench with its vice and a brace.
fn furnished((mut w, mut site): (ServerWorld, BoardSite)) -> (ServerWorld, BoardSite) {
    let vices = creeer_sim::vices::load(&w.data).expect("the vices");
    let bench = &site.cog;
    let mouth = bench.at(VICE_AT, TOP_HEIGHT, -0.5 * TOP_WIDTH);
    let vice = w.mount_vice(bench.bench, &vices[0], (mouth, -bench.north));
    site.vice = Some(vice.expect("a vice"));
    // A brace behind it, for its middle (ADR-0157; beside it the paper laid on the blank lay on that
    // too, and nothing was rubbed off).
    let on = (
        site.cog.at(BRACE_AT.0, TOP_HEIGHT, BRACE_AT.1),
        site.cog.east,
        site.cog.up(),
    );
    let flat = frame_quat(site.cog.east, -site.cog.north, site.cog.up());
    let brace = tool_item(&mut w, "brace", on, (0.0, 0.0), flat);
    site.tools.push(brace);
    for _ in 0..90 {
        w.step();
    }
    (w, site)
}

/// The bench with `piece` on it, its middle at `middle`, and the tools.
fn bench_with(terrain: Arc<Terrain>, piece: Piece, middle: (f64, f64)) -> (ServerWorld, BoardSite) {
    let (mut w, cog) = cog_world(terrain);
    let up = cog.up();
    // What the cog bench is worked with goes: the blank, its holdfast, the stones.
    let over = |w: &ServerWorld, id: EntityId| {
        w.index(id).is_some_and(|i| {
            let p = w.world.bodies[i].structure.position[0] - cog.ground;
            p.dot(up) > 0.1 && p.length() < 2.0
        })
    };
    let ids: Vec<EntityId> = w.ids().to_vec();
    for id in ids {
        if id != cog.bench && over(&w, id) {
            w.remove_item(id);
        }
    }
    let turn = frame_quat(cog.east, up, cog.north);
    let over = |thick: f64| cog.at(middle.0, TOP_HEIGHT + 0.5 * thick + 0.001, middle.1);
    let board = match piece {
        Piece::Sawn(size) => {
            let cut = FaceSurface::CutWood;
            let at = over(size.y);
            solid_box(&mut w, size, "spruce_c24", cut, at, turn, false)
        }
        Piece::Cut(solid) => {
            let flat = frame_quat(cog.east, -cog.north, up);
            solid_at(&mut w, *solid, over(cut_cog::THICK), flat)
        }
    };
    let flat = frame_quat(cog.north, cog.east, up);
    let along = frame_quat(cog.east, -cog.north, up);
    let tools = [
        ("bow_saw", -0.45, 0.02, flat),
        ("scribe", 0.0, -0.20, along),
        ("knife", -0.02, -0.10, along),
        ("file", 0.03, 0.14, along),
    ]
    .map(|(name, x, z, turn)| {
        let on = (cog.at(x, TOP_HEIGHT, z), cog.east, up);
        tool_item(&mut w, name, on, (0.0, 0.0), turn)
    })
    .to_vec();
    for _ in 0..90 {
        w.step();
    }
    (
        w,
        BoardSite {
            cog,
            board,
            tools,
            vice: None,
            stand: None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::scenes::terrain;

    /// Everything lies where it was put and stays there, on a whole bench.
    #[test]
    fn the_board_and_its_tools_lie_still_on_the_bench() {
        for stage in [board_world, blank_world, drawing_world, cut_cog_world] {
            lies_still(stage(terrain()));
        }
    }

    fn lies_still((mut w, site): (ServerWorld, BoardSite)) {
        let things: Vec<EntityId> = site.tools.iter().copied().chain([site.board]).collect();
        let at = |w: &ServerWorld, id: EntityId| {
            let i = w.index(id).expect("still there");
            w.world.bodies[i].structure.position[0]
        };
        // (A bench's planks broke at their nailed ends as the board was laid on them.)
        let bench = w.index(site.cog.bench).expect("the bench");
        assert_eq!(w.world.bodies[bench].structure.elements_broken(), 0);
        // (The pad it stands on, itself, the board and the four tools, a vice's jaw, its two
        // screws, a brace and the shaft's two posts: no piece of it.)
        let vice = if site.vice.is_some() { 4 } else { 0 };
        let most = 7 + vice + site.stand.as_ref().map_or(0, |s| s.posts.len());
        let all: Vec<_> = (w.ids().iter())
            .map(|id| (*id, (at(&w, *id) - site.cog.ground).length()))
            .collect();
        assert!(all.len() <= most, "the bench came apart: {all:?}");
        let before: Vec<DVec3> = things.iter().map(|id| at(&w, *id)).collect();
        for _ in 0..180 {
            w.step();
        }
        for (id, was) in things.iter().zip(before) {
            let now = at(&w, *id);
            assert!((now - was).length() < 1e-3, "{id:?} moved");
            assert!((now - site.cog.ground).dot(site.cog.up()) > TOP_HEIGHT);
        }
    }
}
