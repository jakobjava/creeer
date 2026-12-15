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

/// The placed holdfast's stub end: its hull vertex highest along
/// `site.up()` (world point), derived from the body as placed - the
/// tap test's `hull_point` pattern, so a kit change to the bars moves
/// the aim with the stub instead of missing it.
fn stub_top(w: &ServerWorld, site: &CogSite, hf: EntityId) -> DVec3 {
    let i = w.index(hf).expect("holdfast body");
    let body = &w.world.bodies[i];
    let s = &body.structure;
    let up = site.up();
    (body.shapes.iter())
        .filter_map(|(node, shape)| {
            let creeer_physics::world::shape::Shape::Hull(h) = shape else {
                return None;
            };
            let (c, q) = (s.position[*node], s.orientation[*node]);
            h.vertices().iter().map(|v| c + q * *v).max_by(|a, b| {
                (a - site.ground)
                    .dot(up)
                    .total_cmp(&(b - site.ground).dot(up))
            })
        })
        .max_by(|a, b| {
            (a - site.ground)
                .dot(up)
                .total_cmp(&(b - site.ground).dot(up))
        })
        .expect("a hull vertex")
}

/// A holdfast jammed home on an already-settled bench: placed at nominal
/// geometry, then hammerstone lumps dropped on its derived stub top
/// drive the diagonal wedge dynamically - the order a player's hands
/// work in (tap it home). Placement and settling alone leave the
/// shank loose in its slot (measured: east slips at ~50 N).
pub fn jam_home(w: &mut ServerWorld, site: &CogSite) -> EntityId {
    let basalt = creeer_sim::items::kit::Densities::from_data(&w.data)
        .expect("densities")
        .of("basalt")
        .expect("basalt in the packs");
    let up = site.up();
    let lump = |basalt: f64| {
        creeer_sim::items::Item::Piece(
            creeer_sim::items::Piece::solid(
                "basalt",
                basalt,
                creeer_sim::items::Form::Lump {
                    size: DVec3::new(0.10, 0.08, 0.06),
                },
            ),
            Vec::new(),
        )
    };
    let mut hf = jam_holdfast(w, site);

    // Drops on the stub's derived top end: each lump falls onto the stub
    // and drives the diagonal wedge deeper. The first drop's closest
    // approach is asserted (contact happened, not merely aimed at);
    // later drops aim from the then-current stub pose - the jam shifts
    // in its slot under each blow, so a fixed point assert would chase
    // a moving stub (measured closests recorded in the round-4 report).
    // One laid asleep loose between drops is re-jammed fresh (the tap
    // test's pattern). Lumps are left lying by the slot, as a dropped
    // hammerstone would be.
    for drop in 0..6 {
        if w.index(hf).is_none() {
            hf = jam_holdfast(w, site);
        }
        let stub = stub_top(w, site, hf);
        // Aim east of the derived stub end by the lump's half width
        // (0.05 m, its 0.10 m size above) less the shank radius
        // (0.0095 m, kit bars): the lump lands straddling the stub,
        // its west face near the shank centreline and clear of the
        // blank's east face (a centred lump's corner catches the
        // blank's top-east corner and pins it for the lift; measured).
        let stone = w.add_item(lump(basalt), stub + up * 0.208 + site.east * 0.0405, false);
        let mut closest = f64::MAX;
        for _ in 0..90 {
            w.step();
            if let Some(si) = w.index(stone) {
                let at = w.world.bodies[si].structure.position[0];
                closest = closest.min((at - stub).length());
            }
        }
        if drop == 0 {
            assert!(
                closest < 0.09,
                "jam_home: dropped lump never reached the stub (closest {closest:.3} m)"
            );
        }
    }
    // After the final drop the jam may be laid asleep in its slot (the
    // base staging's normal handover state: no body, pose preserved as
    // scenery, promoted again on contact). That is not dangling; a jam
    // knocked clear out of the slot is. Laid centres project to the
    // terrain surface, so the check is horizontal (east/north against
    // the slot) on the forged tool's laid entry. Fail loudly only for
    // the latter.
    if w.index(hf).is_none() {
        let laid_in_slot = w.laid_since(0).0.iter().any(|l| {
            let r = l.centre - site.ground;
            let dx = r.dot(site.east) - CogSite::SLOT_X;
            let dz = r.dot(site.north) - CogSite::SLAB_Z;
            l.word == "tool" && (dx * dx + dz * dz).sqrt() < 0.05
        });
        if !laid_in_slot {
            panic!("jam_home: holdfast laid aside by the final drop (dangling CogSite.holdfast)");
        }
        return hf;
    }
    hf
}
