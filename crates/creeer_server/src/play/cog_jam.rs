//! The cog bench's holdfast: its forged bars and the jam that seats them
//! past the blank's east face. Split from `cog.rs` for the 400-line limit.

use super::CogSite;
use crate::ServerWorld;
use creeer_building::bench;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::entity::EntityId;

const LEAN: f64 = 0.21; // shank from vertical (rad, ~12°: research §1.5's 10–15°)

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
    // The made hull's centroid in the assembly frame: the body sits there
    // (`item_bodies::made_hull`, the one implementation, review #7).
    let centroid = match &item {
        creeer_sim::items::Item::Made(a) => crate::world::item_bodies::made_hull(a).1,
        _ => DVec3::ZERO,
    };
    let (sin, cos) = creeer_math::det::sin_cos(LEAN);
    // Assembly axes in the world: +x down the shank (leaning west at the
    // foot), +y along the jaw (west, rising a touch), +z north.
    let ax = -east * sin - up * cos;
    let ay = -east * cos + up * sin;
    let az = ax.cross(ay);
    let bend = {
        let (jaw_len, tip_len) = (0.03, 0.08);
        // The tip reaches down the blank's east face to the bench top:
        // its west face is the east stop, flush with the blank's face.
        let tip_y = bench::TOP_HEIGHT + 0.001;
        // Tip end at the bench top: bend.y + jaw*sin - tip*cos = tip_y.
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

/// A holdfast jammed home on an already-settled bench: placed at nominal
/// geometry, then driven down its shank by hammerstone lumps dropped on
/// the stub's top end (east of the slot, where the shank's stub ends),
/// so the wedge is driven dynamically after the bench and blank have
/// settled — the order a player's hands work in (tap it home).
/// Placement and settling alone leave the shank loose in its slot
/// (measured: east slips at ~50 N). Shared with `fix-audit-fasteners-side`
/// (ANSWERS 09:26); the sustained-load variant is in `cog.rs`'s caller.
pub fn jam_home(w: &mut ServerWorld, site: &CogSite) -> EntityId {
    let basalt = creeer_sim::items::kit::Densities::from_data(&w.data)
        .expect("densities")
        .of("basalt")
        .expect("basalt in the packs");
    let mut hf = jam_holdfast(w, site);
    // Drops on the stub's top end (x from the bend geometry in
    // `jam_holdfast`: bend x + shank length's east run): each lump
    // falls onto the stub and drives the diagonal wedge deeper. One
    // laid asleep loose between drops is re-jammed fresh (the tap
    // test's pattern). The lumps are left lying by the slot, as a
    // dropped hammerstone would be.
    for _ in 0..6 {
        if w.index(hf).is_none() {
            hf = jam_holdfast(w, site);
        }
        let stone = creeer_sim::items::Piece::solid(
            "basalt",
            basalt,
            creeer_sim::items::Form::Lump {
                size: DVec3::new(0.10, 0.08, 0.06),
            },
        );
        w.add_item(
            creeer_sim::items::Item::Piece(stone, Vec::new()),
            site.at(0.178, 1.22, CogSite::SLAB_Z),
            false,
        );
        for _ in 0..90 {
            w.step();
        }
    }
    hf
}
