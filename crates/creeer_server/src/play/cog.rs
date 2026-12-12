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
use creeer_math::glam::{DMat3, DQuat, DVec3};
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
    /// tip rests on the slab's top at this corner (10 mm overhang).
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

const LEAN: f64 = 0.21; // shank from vertical (rad, ~10°: research §1.5's 10–15°)

/// The holdfast's pieces (`made in cog_world`): steel bars from the packs'
/// hardened steel density, bent by `hook_bar` with the bend holding at the
/// steel's shear strength over the shank's section.
fn holdfast_item(w: &ServerWorld) -> creeer_sim::items::Item {
    use creeer_sim::items::{Form, Piece};
    let densities = creeer_sim::items::kit::Densities::from_data(&w.data).expect("densities");
    let rho = densities.of("steel_hardened").expect("steel_hardened");
    // Von Mises: shear is a hardened steel's tensile strength x 0.577 (its law's ratio).
    let shear = densities
        .strength("steel_hardened")
        .expect("steel strength")
        * 0.577;
    let rod = |radius: f64, length: f64| {
        Piece::solid("steel_hardened", rho, Form::Rod { radius, length })
    };
    creeer_sim::items::Item::Made(Box::new(
        creeer_sim::making::hook_bar(
            rod(0.0095, 0.15),
            rod(0.0095, 0.03),
            rod(0.008, 0.08),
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

    // The timbers dropped in a row on the ground south of the bench, then
    // put in their places (staging, as the bridge demo puts its timber).
    let row = |w: &mut ServerWorld, name: &str, n: usize, dx: f64, dz: f64| {
        (0..n)
            .map(|k| {
                #[allow(clippy::cast_precision_loss)] // a few
                let kf = k as f64;
                drop_kit(w, name, at(dx * kf, 0.3, dz))
            })
            .collect::<Vec<_>>()
    };
    let slabs = row(&mut w, "bench top slab", bench::TOP_SLABS, 0.16, -0.9);
    let bearers = row(&mut w, "bench bearer", 2, 0.0, -1.2);
    let legs = row(&mut w, "bench leg", 4, 0.16, -1.5);
    let stretchers = row(&mut w, "bench stretcher", 2, 0.0, -1.8);
    let hook = drop_kit(&mut w, "bench hook batten", at(0.0, 0.3, -2.1));
    let slab = drop_kit(&mut w, "gear blank", at(0.0, 0.3, -2.4));

    let top_y = bench::TOP_HEIGHT - 0.5 * bench::SLAB_THICKNESS;
    for (i, id) in slabs.iter().enumerate() {
        place(
            &mut w,
            *id,
            at(bench::slab_centre_x(i), top_y, 0.0),
            north,
            up,
        );
    }
    let bearer_y = bench::TOP_HEIGHT - bench::SLAB_THICKNESS - 0.5 * bench::BEARER_HEIGHT;
    for (id, z) in bearers.iter().zip([-bench::BEARER_Z, bench::BEARER_Z]) {
        place(&mut w, *id, at(0.0, bearer_y, z), east, up);
    }
    for (id, (x, z)) in legs.iter().zip([
        (-bench::LEG_X, -bench::LEG_Z),
        (-bench::LEG_X, bench::LEG_Z),
        (bench::LEG_X, -bench::LEG_Z),
        (bench::LEG_X, bench::LEG_Z),
    ]) {
        place(
            &mut w,
            *id,
            at(
                x,
                0.5 * (bench::TOP_HEIGHT - bench::SLAB_THICKNESS - bench::BEARER_HEIGHT),
                z,
            ),
            up,
            north,
        );
    }
    for (id, z) in stretchers.iter().zip([-bench::LEG_Z, bench::LEG_Z]) {
        place(&mut w, *id, at(0.0, bench::STRETCHER_Y, z), east, up);
    }
    place(
        &mut w,
        hook,
        at(
            0.0,
            bench::TOP_HEIGHT + 0.5 * bench::HOOK_HEIGHT,
            -0.5 * bench::TOP_WIDTH + 0.5 * bench::HOOK_WIDTH,
        ),
        east,
        -up,
    );
    // The blank: front face on the hook's back, east face at the dog slot.
    let sc = CogSite {
        bench: slabs[0],
        slab,
        holdfast: slab,
        ground,
        east,
        north,
    };
    let c = sc.slab_centre();
    place(&mut w, slab, at(c.x, c.y, c.z), east, up);

    // Nailed: slabs to the south bearer (root follows the first part, as
    // the bridge demo), the north bearer into the first slab and looped to
    // each slab, bearers pegged to legs, legs pegged to stretchers, the
    // hook nailed down through into two slabs.
    let iface = bench::TOP_HEIGHT - bench::SLAB_THICKNESS;
    let mut root = slabs[0];
    w.fasten_now(
        (slabs[0], bearers[0]),
        at(bench::slab_centre_x(0), iface, -bench::BEARER_Z),
        "nail_100",
    )
    .expect("south bearer to first slab");
    w.fasten_now(
        (slabs[0], bearers[1]),
        at(bench::slab_centre_x(0), iface, bench::BEARER_Z),
        "nail_100",
    )
    .expect("north bearer to first slab");
    for (i, id) in slabs.iter().enumerate().skip(1) {
        let x = bench::slab_centre_x(i);
        w.fasten_now((*id, root), at(x, iface, -bench::BEARER_Z), "nail_100")
            .unwrap_or_else(|e| panic!("slab {i} to south bearer: {e}"));
        root = *id;
        w.nail_within(
            root,
            at(x, iface, bench::BEARER_Z),
            (north, east),
            "nail_100",
        )
        .unwrap_or_else(|e| panic!("slab {i} looped to north bearer: {e}"));
    }
    let leg_top = bench::TOP_HEIGHT - bench::SLAB_THICKNESS - bench::BEARER_HEIGHT;
    for (leg, (x, z)) in legs.iter().zip([
        (-bench::LEG_X, -bench::LEG_Z),
        (-bench::LEG_X, bench::LEG_Z),
        (bench::LEG_X, -bench::LEG_Z),
        (bench::LEG_X, bench::LEG_Z),
    ]) {
        w.fasten_now(
            (root, *leg),
            at(x, leg_top + 0.5 * bench::BEARER_HEIGHT, z),
            "peg_25",
        )
        .unwrap_or_else(|e| panic!("leg at {x},{z} pegged: {e}"));
    }
    for (st, z) in stretchers.iter().zip([-bench::LEG_Z, bench::LEG_Z]) {
        let west = -(bench::LEG_X - 0.5 * bench::LEG_SECTION);
        w.fasten_now((root, *st), at(west, bench::STRETCHER_Y, z), "peg_25")
            .unwrap_or_else(|e| panic!("stretcher at {z} pegged west: {e}"));
        w.nail_within(root, at(-west, bench::STRETCHER_Y, z), (up, east), "peg_25")
            .unwrap_or_else(|e| panic!("stretcher at {z} pegged east: {e}"));
    }
    let hook_at = |i: usize| {
        at(
            bench::slab_centre_x(i),
            bench::TOP_HEIGHT + 0.5 * bench::HOOK_HEIGHT,
            -0.5 * bench::TOP_WIDTH + 0.5 * bench::HOOK_WIDTH,
        )
    };
    w.fasten_now((hook, root), hook_at(4), "nail_75")
        .unwrap_or_else(|e| panic!("hook to slab 4: {e}"));
    root = hook;
    w.nail_within(root, hook_at(5), (east, north), "nail_75")
        .unwrap_or_else(|e| panic!("hook looped to slab 5: {e}"));
    // The bench structure keeps the root's id (the last part fastened in).
    let bench_id = root;

    // The holdfast: forged bars as one made item, tapped into the dog
    // slot past the blank's east edge, jaw over its top corner, shank
    // angled in the slot. A made item's body is one convex hull about its
    // bars, so its diagonal face (shank foot to tip) is real geometry the
    // jam must reckon with: the bend is placed (in the bench's east-up
    // plane, at the chosen lean) so the tip's end rests on the blank's
    // top (1 mm tapped in, the preload) and the shank passes through the
    // slot's middle at the bench top — the diagonal then bears on the
    // slot's west corner and the shank wedges across the slot, which is
    // the jam (measured, ADR-00XX). Placed with the shank through solid
    // top slab instead, the hull drives through the bench and explodes.
    let item = holdfast_item(&w);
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
        let slab_top = bench::TOP_HEIGHT + 0.001;
        // Tip end on the blank's top: bend.y + jaw*sin - tip*cos = slab_top.
        let by = slab_top - jaw_len * sin + tip_len * cos;
        // Shank through the slot's middle at the bench top: t along ax
        // from the bend to bench-top height, bend.x from that point.
        let t = (bench::TOP_HEIGHT - by) / -cos;
        let bx = CogSite::SLOT_X - t * -sin;
        DVec3::new(bx, by, CogSite::SLAB_Z)
    };
    let bend_world = at(bend.x, bend.y, bend.z);
    // The hull's centroid in the assembly frame: the body sits there.
    let centroid = hull_centroid(&item);
    let turn = DQuat::from_mat3(&DMat3::from_cols(ax, ay, az));
    let placed_at = bend_world + turn * centroid;
    let hf = w.add_item(item, bend_world, false);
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

/// The made hull's centroid in its assembly frame (the point a made
/// item's body node sits at, `item_bodies::made_hull`).
fn hull_centroid(item: &creeer_sim::items::Item) -> DVec3 {
    use creeer_physics::world::hull::Hull;
    use creeer_sim::items::{Form, Item};
    let Item::Made(a) = item else {
        return DVec3::ZERO;
    };
    let mut points = Vec::new();
    for p in &a.parts {
        let half = match p.piece.form {
            Form::Block { size } | Form::Lump { size } => size * 0.5,
            Form::Ball { radius } => DVec3::splat(radius),
            Form::Rod { radius, length } => DVec3::new(0.5 * length, radius, radius),
        };
        for k in 0..8 {
            let corner = DVec3::new(
                if k & 1 == 0 { -half.x } else { half.x },
                if k & 2 == 0 { -half.y } else { half.y },
                if k & 4 == 0 { -half.z } else { half.z },
            );
            points.push(p.at + p.turn * corner);
        }
    }
    Hull::new(&points).expect("parts make a hull").1
}
