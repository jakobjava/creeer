//! The cog bench's holdfast: its forged bars and the jam that seats them
//! past the blank's east face. Split from `cog.rs` for the 400-line limit.

use super::CogSite;
use crate::ServerWorld;
use creeer_building::bench;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::entity::EntityId;

/// The shank from vertical (rad): as far as its hole lets it, 19 mm in 22 through 55 mm of top.
const LEAN: f64 = 0.05;

/// The holdfast's pieces (`made in cog_world`): the kit's steel bars
/// (`holdfast shank`/`jaw`/`tip` in `data/kit.ron`, the single spec for
/// their sizes — review #6), bent by `hook_bar` with the bend holding at
/// the steel's shear strength over the shank's section.
fn holdfast_item(w: &ServerWorld) -> creeer_sim::items::Item {
    use creeer_sim::items::Item;
    let densities = creeer_sim::items::kit::Densities::from_data(&w.data).expect("densities");
    // Von Mises: shear is a hardened steel's tensile strength x 0.577 (its law's ratio).
    let shear = densities
        .strength("steel_hardened")
        .expect("steel strength")
        * 0.577;
    let kit = creeer_sim::items::kit::kit(&w.data).expect("kit");
    let bar = |name: &str| {
        let entry = kit
            .iter()
            .find(|k| k.name == name)
            .unwrap_or_else(|| panic!("no kit {name}"));
        match densities.make(entry).expect("holdfast bar") {
            Item::Piece(p, _) => p,
            _ => unreachable!("a kit bar is a piece"),
        }
    };
    creeer_sim::items::Item::Made(Box::new(
        creeer_sim::making::hook_bar(
            bar("holdfast shank"),
            bar("holdfast jaw"),
            bar("holdfast tip"),
            shear,
        )
        .expect("bent bars"),
    ))
}

/// A forged holdfast jammed in `site`'s dog slot past the blank's east
/// face (the staged jam `cog_world` makes and the hammer tests re-make
/// when the staged one was laid aside as scenery while it slept through
/// staging — on the pad it sleeps at once; on bare soil the jam's
/// micro-creep kept it awake by accident, T05a). The caller steps the
/// world for the jam to take its bite.
pub fn jam_holdfast(w: &mut ServerWorld, site: &CogSite) -> EntityId {
    let (east, up) = (site.east, site.up());
    let item = holdfast_item(w);
    // The made hull's centroid in the assembly frame: the body sits there.
    let centroid = centroid(&item);
    let (sin, cos) = creeer_math::det::sin_cos(LEAN);
    // Assembly axes in the world: +x down the shank (leaning west at the
    // foot), +y along the jaw (west, rising a touch), +z north.
    let ax = -east * sin - up * cos;
    let ay = -east * cos + up * sin;
    let az = ax.cross(ay);
    let bend = {
        let (jaw_len, tip_len) = (0.14, 0.035);
        // The tip's end stands on the blank: bend.y + jaw*sin - tip*cos = tip_y.
        let tip_y = bench::TOP_HEIGHT + CogSite::SLAB_THICK + 0.001;
        let by = tip_y - jaw_len * sin + tip_len * cos;
        // Shank through the slot's middle at the bench top: t along ax
        // from the bend to bench-top height, bend.x from there.
        let t = (bench::TOP_HEIGHT - by) / -cos;
        let bx = CogSite::SLOT_X - t * -sin;
        DVec3::new(bx, by, CogSite::SLAB_Z)
    };
    let turn = DQuat::from_mat3(&DMat3::from_cols(ax, ay, az));
    let placed_at = site.at(bend.x, bend.y, bend.z) + turn * centroid;
    let hf = w.add_item(item, site.at(bend.x, bend.y, bend.z), false);
    let i = w.index(hf).expect("holdfast body");
    let hf_body = &mut w.world.bodies[i];
    hf_body.structure.position[0] = placed_at;
    hf_body.structure.orientation[0] = turn;
    hf_body.solver.reset_history(&hf_body.structure);
    hf
}

/// The weight leant on the holdfast's bend to drive it home (N): a grown person's.
const LEANT: f64 = 700.0;

/// A holdfast jammed home on the settled bench: placed, leant on at its bend with a person's
/// weight for half a second, and let go. What friction locks stays; what it does not is lost.
/// (Hammerstones dropped on it left no bite: a blow of under a millisecond is spread over a
/// tick, 80 N for some thousand, ADR-0153.)
pub fn jam_home(w: &mut ServerWorld, site: &CogSite) -> EntityId {
    let centre = centroid(&holdfast_item(w));
    let hf = jam_holdfast(w, site);
    for k in 0..60 {
        if let Some(i) = w.index(hf) {
            let s = &mut w.world.bodies[i].structure;
            // Off over as long as it was on: a weight taken away, not dropped.
            let force = site.up() * -LEANT * (f64::from(60 - k) / 30.0).min(1.0);
            let bend = s.orientation[0] * -centre;
            (s.load[0], s.torque[0]) = (force, bend.cross(force));
        }
        w.step();
    }
    if let Some(i) = w.index(hf) {
        let s = &mut w.world.bodies[i].structure;
        (s.load[0], s.torque[0]) = (DVec3::ZERO, DVec3::ZERO);
    }
    hf
}

/// Where the body of a made `item` has its centre, in the thing's own frame.
fn centroid(item: &creeer_sim::items::Item) -> DVec3 {
    match item {
        creeer_sim::items::Item::Made(a) => crate::world::item_bodies::made_hull(a).1,
        _ => DVec3::ZERO,
    }
}
