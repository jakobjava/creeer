//! The cog bench (G3.1 phase 2 step 3, research §1.5/§3.4): a workbench
//! staged assembled in a creative world — ten top slabs at 0.90 m with
//! dog-hole gaps on bearers, legs and stretchers, a hook batten nailed on
//! the front edge, a gear blank slab against the hook and a steel
//! holdfast jammed in the dog hole past its edge (the [`CogSite`]). This
//! is creative/test staging only: in play the bench is timbers the player
//! nails together themselves (the starter folio, `creeer_building::bench`),
//! the blank is their sawn slab and the holdfast a forged hooked bar
//! (`creeer_sim::making::hook_bar`) they tap in by hand. Every joint here
//! is the one a player's hands make (`fasten_now`/`nail_within`, the
//! bridge demo's path), and the holdfast is an ordinary made item body:
//! its holding is contact, friction and geometry or it is nothing.
//!
//! The bench stands 1.8 m north of the spawn, its length east, the
//! player side (`-z`, the hook) to the south. Settled before it is
//! handed over: the holdfast tapped home (placed a finger's breadth
//! proud, jaw on the blank, shank angled in its hole) and the blank
//! against the hook, then stepped until the jam settles.

use super::scenes::world;
use crate::ServerWorld;
use crate::world::site::BridgeSite;
use creeer_building::bench;
use creeer_building::fasteners::Fastener;
use creeer_materials::MaterialTable;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_physics::structure::Material;
use creeer_net::entity::EntityId;
use creeer_net::message::Command;
use creeer_terrain::Terrain;
use creeer_terrain::geology::deposits::tangent_frame;
use std::sync::Arc;

/// Where the cog bench's things are (the bridge site's pattern).
#[derive(Clone, Debug, PartialEq)]
pub struct CogSite {
    /// The bench (one nailed structure).
    pub bench: EntityId,
    /// The gear blank slab on it, against the hook.
    pub slab: EntityId,
    /// The holdfast in the dog hole past the slab's east edge.
    pub holdfast: EntityId,
    /// The ground under the bench's middle, and the level ways (east, up,
    /// north) there: a local bench point `(x, y, z)` is
    /// `ground + east*x + up*y + north*z`.
    pub ground: DVec3,
    pub east: DVec3,
    pub north: DVec3,
}

impl CogSite {
    /// A bench-local point in the world.
    pub fn at(&self, x: f64, y: f64, z: f64) -> DVec3 {
        self.ground + self.east * x + self.up() * y + self.north * z
    }

    /// Up at the bench.
    pub fn up(&self) -> DVec3 {
        self.ground.normalize()
    }

    /// The slab's east face (m, bench-local `x`), west of the dog slot its
    /// holdfast sits in (slot `0.120..0.142`, centre `0.131`): the jaw's
    /// tip runs down this face from the slab's top to the bench top, its
    /// west face flush with the slab's face — the east stop.
    pub const SLAB_EAST: f64 = 0.094;
    /// The slab's centre across (m, bench-local `z`): its front face on
    /// the hook batten's back (`-0.28 + hook width`).
    pub const SLAB_Z: f64 = -0.08;
    /// The dog slot's centre along `x` (m) for the slab's holdfast.
    pub const SLOT_X: f64 = 0.131;
    /// The slab's size (m): the gear blank, 350 × 40 × 350 mm.
    pub const SLAB: f64 = 0.35;
    pub const SLAB_THICK: f64 = 0.04;

    /// The slab's centre in bench-local coordinates.
    pub fn slab_centre(&self) -> DVec3 {
        DVec3::new(
            Self::SLAB_EAST - 0.5 * Self::SLAB,
            bench::TOP_HEIGHT + 0.5 * Self::SLAB_THICK,
            Self::SLAB_Z,
        )
    }
}

/// Body `id` put with its centre at `centre`, its frame's `x` along
/// `x_axis` and its `y` along `y_axis` (right-handed), at rest.
fn place(w: &mut ServerWorld, id: EntityId, centre: DVec3, x_axis: DVec3, y_axis: DVec3) {
    let Some(i) = w.index(id) else { return };
    let x = x_axis.normalize();
    let y = y_axis.reject_from(x).normalize();
    let body = &mut w.world.bodies[i];
    body.structure.position[0] = centre;
    body.structure.orientation[0] = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y)));
    body.solver.reset_history(&body.structure);
}

/// Kit item `name` dropped by `w` (a creative command), its entity id.
fn drop_kit(w: &mut ServerWorld, name: &str, at: DVec3) -> EntityId {
    let item = BridgeSite::kit_index(&w.data, name).unwrap_or_else(|| panic!("no kit {name}"));
    let known: std::collections::BTreeSet<EntityId> = w.ids().iter().copied().collect();
    w.apply(&Command::Kit { item, at }, None)
        .unwrap_or_else(|e| panic!("kit {name}: {e}"));
    *w.ids()
        .iter()
        .find(|id| !known.contains(id))
        .unwrap_or_else(|| panic!("kit {name} made no body"))
}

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

/// The cog bench's world: bench nailed, blank against the hook, holdfast
/// jammed past it, settled (see the module).
pub fn cog_world(terrain: Arc<Terrain>) -> (ServerWorld, CogSite) {
    let mut w = world(terrain);
    let spawn = w.spawn();
    let up0 = spawn.normalize();
    let (east, north) = tangent_frame(up0);
    // The flattest bench-sized patch near the spawn (the bench's feet must
    // all stand on the one ground plane its top height is measured from).
    let mut ground = w.ground_under(spawn + north * 1.8);
    let mut flattest = f64::INFINITY;
    for dn in [1.2, 1.5, 1.8, 2.1, 2.4] {
        for de in [-0.6, -0.3, 0.0, 0.3, 0.6] {
            let c = spawn + north * dn + east * de;
            let g = w.ground_under(c);
            let u = g.normalize();
            let feet: Vec<f64> = [
                (-bench::LEG_X, -bench::LEG_Z),
                (-bench::LEG_X, bench::LEG_Z),
                (bench::LEG_X, -bench::LEG_Z),
                (bench::LEG_X, bench::LEG_Z),
            ]
            .iter()
            .map(|(x, z)| {
                (w.ground_under(g + tangent_frame(u).0 * x + tangent_frame(u).1 * z) - g).dot(u)
            })
            .collect();
            let range = feet.iter().fold(f64::MIN, |a, b| a.max(*b))
                - feet.iter().fold(f64::MAX, |a, b| a.min(*b));
            if range < flattest {
                (flattest, ground) = (range, g);
            }
        }
    }
    let up = ground.normalize();
    let at = |x: f64, y: f64, z: f64| ground + east * x + up * y + north * z;

    // The bench's members and fastenings are the one geometry
    // (`bench::parts()`/`fastenings()`, review #1): kit timbers dropped
    // south of the bench, put in their parts() places, fastened in
    // fastenings() order with the joints a player's hands make
    // (`fasten_now`/`nail_within`, the bridge demo's path).
    let materials = MaterialTable::from_data(&w.data).expect("materials");
    let wood = materials.get("spruce_c24").expect("spruce_c24");
    let material: Material = wood.structural(293.15).into();
    let all_fasteners = Fastener::all(&w.data).expect("fasteners");
    let fastener = |n: &str| {
        all_fasteners
            .iter()
            .find(|f| f.name == n)
            .unwrap_or_else(|| panic!("no fastener {n}"))
    };
    let parts = bench::parts(material);
    let fastenings = bench::fastenings(
        &materials,
        "spruce_c24",
        fastener("nail_100"),
        fastener("peg_25"),
        fastener("nail_75"),
    )
    .expect("bench fastenings");
    // Which kind of part index `i` is (for its kit name and fastener).
    let class = |i: usize| -> u8 {
        match i {
            i if i < bench::TOP_SLABS => 0,
            bench::BEARER_SOUTH | bench::BEARER_NORTH => 1,
            bench::LEG_SOUTH_WEST..=bench::LEG_NORTH_EAST => 2,
            bench::STRETCHER_SOUTH | bench::STRETCHER_NORTH => 3,
            _ => 4,
        }
    };
    let kit_name = |i: usize| match class(i) {
        0 => "bench top slab",
        1 => "bench bearer",
        2 => "bench leg",
        3 => "bench stretcher",
        _ => "bench hook batten",
    };
    // Dropped in rows south of the bench (staging), then put in their
    // parts() places below, in parts() order.
    let mut ent: Vec<EntityId> = Vec::with_capacity(parts.len());
    for (dx, dz, n) in [
        (0.16, -0.9, bench::TOP_SLABS),
        (0.0, -1.2, 2),
        (0.16, -1.5, 4),
        (0.0, -1.8, 2),
    ] {
        for k in 0..n {
            #[allow(clippy::cast_precision_loss)] // a few
            let kf = k as f64;
            ent.push(drop_kit(&mut w, kit_name(ent.len()), at(dx * kf, 0.3, dz)));
        }
    }
    ent.push(drop_kit(&mut w, kit_name(ent.len()), at(0.0, 0.3, -2.1)));
    let slab = drop_kit(&mut w, "gear blank", at(0.0, 0.3, -2.4));
    // A bench-local unit direction in the world: normalized locally
    // first, so axis-aligned parts get the exact basis vectors
    // (nail_within compares member directions against the ways given).
    let dir = |v: DVec3| {
        let n = v.normalize();
        east * n.x + up * n.y + north * n.z
    };
    for (i, p) in parts.iter().enumerate() {
        let mid = 0.5 * (p.start + p.end);
        // The item frame's y: up for slabs/bearers/stretchers, north for
        // legs (their length is the item's x), down for the hook.
        let y_axis = match class(i) {
            2 => north,
            4 => -up,
            _ => up,
        };
        place(
            &mut w,
            ent[i],
            at(mid.x, mid.y, mid.z),
            dir(p.end - p.start),
            y_axis,
        );
    }
    // The blank's centre (placed after the bench itself has settled, below).
    let sc = CogSite {
        bench: ent[0],
        slab,
        holdfast: slab,
        ground,
        east,
        north,
    };
    let c = sc.slab_centre();
    place(&mut w, slab, at(c.x, c.y, c.z), east, up);

    // Fastened in fastenings() order: a part joining the structure made so
    // far is merged (the root follows the first part named, as the bridge
    // demo), a repeat crossing inside it is looped with `nail_within`.
    let mut in_root = vec![false; parts.len()];
    let mut root = ent[0];
    for (k, f) in fastenings.iter().enumerate() {
        let (a, b) = (f.a, f.b);
        let pa = &parts[a];
        let on_a = pa.start + (pa.end - pa.start) * (f.on_a / (pa.end - pa.start).length());
        // Slab-to-bearer points sit at the interface (as staged before
        // the one-path refactor): node_at projects them onto both axes.
        let py = if class(a) == 0 && class(b) == 1 {
            bench::TOP_HEIGHT - bench::SLAB_THICKNESS
        } else {
            on_a.y
        };
        // Leg-to-stretcher points sit on the stretcher at its station
        // (its end, where the tenon meets the leg), as staged before.
        let point = if class(a) == 2 && class(b) == 3 {
            let pb = &parts[b];
            let on_b = pb.start + (pb.end - pb.start) * (f.on_b / (pb.end - pb.start).length());
            at(on_b.x, on_b.y, on_b.z)
        } else {
            at(on_a.x, py, on_a.z)
        };
        let name = match (class(a), class(b)) {
            (0, 1) => "nail_100",
            (1, 2) | (2, 3) => "peg_25",
            (4, 0) => "nail_75",
            other => panic!("no fastener for bench parts {other:?}"),
        };
        let why = |e: String| format!("bench fastening {k} (parts {a},{b}): {e}");
        match (in_root[a], in_root[b]) {
            (false, false) => {
                w.fasten_now((ent[a], ent[b]), point, name)
                    .map_err(why)
                    .expect("first bench joint");
                root = ent[a];
                in_root[a] = true;
                in_root[b] = true;
            }
            (true, false) => {
                w.fasten_now((root, ent[b]), point, name)
                    .map_err(why)
                    .expect("bench joint into structure");
                in_root[b] = true;
            }
            (false, true) => {
                w.fasten_now((ent[a], root), point, name)
                    .map_err(why)
                    .expect("bench joint into structure");
                root = ent[a];
                in_root[a] = true;
            }
            (true, true) => {
                w.nail_within(
                    root,
                    point,
                    (dir(parts[a].end - parts[a].start), dir(parts[b].end - parts[b].start)),
                    name,
                )
                .map_err(why)
                .expect("bench loop joint");
            }
        }
    }
    // The bench structure keeps the root's id (the last part fastened in).
    let bench_id = root;

    // The holdfast: forged bars as one made item, tapped into the dog
    // slot past the blank's east edge, its tip down the blank's east face
    // to the bench top, shank angled in the slot. A made item's body is
    // one convex hull about its bars, so its diagonal face (shank foot to
    // tip) is real geometry the jam must reckon with: the bend is placed
    // (in the bench's east-up plane, at the chosen lean) so the tip's end
    // reaches the bench top (its west face flush the blank's east face,
    // the east stop) and the shank passes through the slot's middle at
    // the bench top — the diagonal then bears on the slot's west corner
    // and the shank wedges across the slot, which is the jam (measured,
    // ADR-00XX). Placed with the shank through solid top slab instead,
    // the hull drives through the bench and explodes.
    let item = holdfast_item(&w);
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
    let placed_at = at(bend.x, bend.y, bend.z) + turn * centroid;
    let hf = w.add_item(item, at(bend.x, bend.y, bend.z), false);
    let i = w.index(hf).expect("holdfast body");
    let hf_body = &mut w.world.bodies[i];
    hf_body.structure.position[0] = placed_at;
    hf_body.structure.orientation[0] = turn;
    hf_body.solver.reset_history(&hf_body.structure);

    let site = CogSite {
        bench: bench_id,
        slab,
        holdfast: hf,
        ground,
        east,
        north,
    };
    // Settled: the jam takes its bite and everything rests.
    for _ in 0..150 {
        w.step();
    }
    (w, site)
}
