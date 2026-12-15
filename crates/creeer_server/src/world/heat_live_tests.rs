//! Live-hook hosted staging (G3.2 live hook): player-built matter
//! placed in the hosted `ServerWorld` — hearth slab with seated
//! bed+crucible, oak board solids hinged with a leather bag piece
//! and hollow nozzle piece — settled by physics as placed matter
//! does. Formed chambers, measured geometry and routing are never
//! stated by the staging; the live scan measures them. Pump
//! helpers and tests live in `heat_live_tests2.rs` (400-line split).

use super::item_bodies::body_of;
use super::solids::body_for_solid;
use super::tests::world;
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::{FaceSurface, SolidBody, shapes};

pub(super) const BOARD_L: f64 = 0.75;
pub(super) const BOARD_W: f64 = 0.35;
pub(super) const BOARD_THICK: f64 = 0.025;
/// Pump plan amplitude (rad): tip gap L*sin(0.22) = 0.16 m, inside
/// research 2.5's h_tip band (0.15-0.25 m).
pub(super) const THETA_PLAN: f64 = 0.22;
/// Pump cadence: 26 strokes/min (research 2.5, the scene's rhythm).
pub(super) const CYCLE_S: f64 = 60.0 / 26.0;
/// Open fraction of the cycle (a quick lift, then a slow squeeze).
pub(super) const OPEN_FRAC: f64 = 0.2;
/// Bag piece: flattened hollow leather block (m), skin wall 3 mm.
pub(super) const BAG_SIZE: DVec3 = DVec3::new(0.65, 0.018, 0.30);
pub(super) const BAG_WALL: f64 = 0.003;
/// Nozzle piece on the single-bellows rig: hollow block tube
/// standing on the hearth (m), wall 5 mm, bore 40 x 25 mm.
pub(super) const NOZZLE_SIZE: DVec3 = DVec3::new(0.05, 0.30, 0.035);
pub(super) const NOZZLE_WALL: f64 = 0.005;
/// Pump nozzle piece on the reservoir rig: horizontal tube (m),
/// bore 25 x 25 mm (sized against backflow loss on the intake stroke).
pub(super) const PUMP_NOZZLE_SIZE: DVec3 = DVec3::new(0.09, 0.035, 0.035);
/// Reservoir nozzle piece: standing tube, bore 23 x 11 mm — its
/// outflow at the reservoir weight pressure balances the pump's
/// mean delivery (sized in the tuning runs, ADR addendum).
pub(super) const RES_NOZZLE_SIZE: DVec3 = DVec3::new(0.033, 0.30, 0.021);

pub(super) struct Forge {
    pub(super) ada: EntityId,
    pub(super) slab: EntityId,
    pub(super) crucible: EntityId,
    pub(super) bed: EntityId,
    /// Pump free board (the gripped board in every staging).
    pub(super) upper: EntityId,
    pub(super) lower: EntityId,
    pub(super) bag: EntityId,
    pub(super) nozzle: EntityId,
    pub(super) hinge: DVec3,
    pub(super) frame: DQuat,
    pub(super) axis: DVec3,
    pub(super) east: DVec3,
    pub(super) north: DVec3,
    pub(super) up: DVec3,
    /// Reservoir stage (reservoir staging only).
    pub(super) res_upper: Option<EntityId>,
    pub(super) res_nozzle: Option<EntityId>,
    pub(super) stone: Option<EntityId>,
    pub(super) flap: Option<EntityId>,
}

pub(super) fn settle(w: &mut ServerWorld, ada: EntityId, ticks: usize) {
    let input = AvatarInput::default();
    for _ in 0..ticks {
        w.steer(ada, &input);
        w.step();
    }
}

fn densities_of(w: &ServerWorld) -> creeer_sim::items::kit::Densities {
    w.items.densities.clone().expect("densities load")
}

/// One solid-body entity from a box cell at `centre`.
fn box_solid(
    w: &mut ServerWorld,
    half: DVec3,
    material: &str,
    density: f64,
    centre: DVec3,
    turn: DQuat,
) -> EntityId {
    let cell = shapes::cell_box(DVec3::ZERO, half, FaceSurface::CutWood).expect("box cell");
    let mut solid = SolidBody::from_cells(vec![cell], material, density, None);
    let shift = solid.recenter();
    let body = body_for_solid(&solid, centre + turn * shift, turn, w.items.densities.as_ref())
        .expect("solid body");
    let id = w.add_unlifted(body);
    w.solids.bodies.insert(id, solid);
    id
}

fn clamp_body(w: &mut ServerWorld, id: EntityId) {
    let i = w.index(id).unwrap();
    w.world.bodies[i]
        .structure
        .set_support(0, creeer_physics::structure::Support::Clamped);
}

/// The hearth: 0.15 x 0.15 m fired-clay slab (clamped built-in
/// stone) with crucible nestled in the bed pocket and a 1 kg
/// charcoal bed (grain 0: 50 g lumps, the step-3 construction),
/// clamped at seat-exact poses. Returns ids + slab top centre.
#[allow(clippy::too_many_arguments)]
fn build_hearth(
    w: &mut ServerWorld,
    ada: EntityId,
    feet: DVec3,
    up: DVec3,
    east: DVec3,
    north: DVec3,
) -> (EntityId, EntityId, EntityId, DVec3) {
    // Faces aligned to the tangent frame (an arbitrary roll would
    // inflate the projected footprint the site measures by 2x).
    // The slab is clamped built-in stone (a free slab slides on the
    // slope during the long settles); bed and crucible are free.
    let slab_turn = DQuat::from_mat3(&DMat3::from_cols(-east, up, north)).normalize();
    let slab = box_solid(
        w,
        DVec3::new(0.075, 0.05, 0.075),
        "fired_clay",
        1900.0,
        feet + up * 0.055,
        slab_turn,
    );
    clamp_body(w, slab);
    settle(w, ada, 60);
    let (spos, sturn) = {
        let s = &w.world.bodies[w.index(slab).unwrap()].structure;
        (s.position[0], s.orientation[0])
    };
    let (blo, bhi) = w.solids.bodies[&slab].bounds().expect("slab bounds");
    let bc = (blo + bhi) * 0.5;
    let slab_top = spos + sturn * DVec3::new(bc.x, bhi.y, bc.z);
    let d = densities_of(w);
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut crucible_piece = Piece::solid("fired_clay", 1900.0, Form::Block { size: DVec3::splat(0.06) });
    crucible_piece.wall = 0.005;
    let crucible_item = Item::Piece(crucible_piece, vec![Item::Bulk(Bulk::of(bronze, 0.3, 293.15))]);
    // Crucible nestled in the bed pocket and bed seated on the slab,
    // both clamped at seat-exact poses (built-in hearth matter; a
    // free heap wider than the slab topples off it).
    let crucible_body = body_of(
        &crucible_item,
        slab_top - east * 0.055 - north * 0.03 + up * 0.03,
        w.items.densities.as_ref(),
    );
    let crucible = w.add_unlifted(crucible_body);
    clamp_body(w, crucible);
    w.items.bodies.insert(crucible, crucible_item);
    let mut bed_bulk = Bulk::of(charcoal, 1.0, 950.0);
    bed_bulk.grain = 0.0;
    let bed_item = Item::Bulk(bed_bulk.clone());
    let heap_half = super::hot_site_seat::heap_half(&bed_bulk);
    let bed_body = body_of(
        &bed_item,
        slab_top + east * 0.055 + north * 0.03 + up * (heap_half.y - 0.005),
        w.items.densities.as_ref(),
    );
    let bed = w.add_unlifted(bed_body);
    clamp_body(w, bed);
    w.items.bodies.insert(bed, bed_item);
    settle(w, ada, 60);
    (slab, crucible, bed, slab_top)
}

/// One bellows build at `hinge`: oak boards (lower clamped), leather
/// bag sewn under the fixed board (clamped; between the boards it
/// would block the sweep and launch the free board), nozzle piece
/// clamped at `nozzle_at`, hinge joint. Returns (lower, upper, bag, nozzle).
#[allow(clippy::too_many_arguments)]
fn build_bellows(
    w: &mut ServerWorld,
    hinge: DVec3,
    frame: DQuat,
    axis: DVec3,
    x_dir: DVec3,
    up: DVec3,
    oak_density: f64,
    nozzle_size: DVec3,
    nozzle_at: DVec3,
) -> (EntityId, EntityId, EntityId, EntityId) {
    let half = DVec3::new(BOARD_L / 2.0, BOARD_THICK / 2.0, BOARD_W / 2.0);
    let lower = box_solid(
        w,
        half,
        "oak_green",
        oak_density,
        hinge + x_dir * (BOARD_L / 2.0) - up * (BOARD_THICK / 2.0),
        frame,
    );
    clamp_body(w, lower);
    let upper = box_solid(
        w,
        half,
        "oak_green",
        oak_density,
        hinge + x_dir * (BOARD_L / 2.0) + up * (BOARD_THICK / 2.0),
        frame,
    );
    let mut bag_piece = Piece::solid("leather", 900.0, Form::Block { size: BAG_SIZE });
    bag_piece.wall = BAG_WALL;
    let bag_item = Item::Piece(bag_piece, vec![]);
    let mut bag_body = body_of(
        &bag_item,
        hinge + x_dir * 0.35 - up * (BOARD_THICK / 2.0 + BAG_SIZE.y / 2.0),
        w.items.densities.as_ref(),
    );
    bag_body.structure.orientation[0] = frame;
    let bag = w.add_unlifted(bag_body);
    clamp_body(w, bag);
    w.items.bodies.insert(bag, bag_item);
    let mut nozzle_piece = Piece::solid("fired_clay", 1900.0, Form::Block { size: nozzle_size });
    nozzle_piece.wall = NOZZLE_WALL;
    let nozzle_item = Item::Piece(nozzle_piece, vec![]);
    let mut nozzle_body = body_of(&nozzle_item, nozzle_at, w.items.densities.as_ref());
    nozzle_body.structure.orientation[0] = frame;
    let nozzle = w.add_unlifted(nozzle_body);
    clamp_body(w, nozzle);
    w.items.bodies.insert(nozzle, nozzle_item);
    let mut joint = Joint::new(
        &w.world,
        (
            (w.index(lower).unwrap(), 0),
            Some((w.index(upper).unwrap(), 0)),
        ),
        (hinge, axis, x_dir),
        JointKind::Hinge { range: None },
    );
    joint.collide = true;
    w.world.join(joint);
    (lower, upper, bag, nozzle)
}

struct Frame0 {
    ada: EntityId,
    centre: DVec3,
    up: DVec3,
    east: DVec3,
    north: DVec3,
    x_dir: DVec3,
    z: DVec3,
    frame: DQuat,
    oak_density: f64,
}

fn frame0(w: &mut ServerWorld) -> Frame0 {
    let ada = w.avatar_of("ada");
    settle(w, ada, 60);
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, centre);
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let x_dir = -east;
    let z = x_dir.cross(up).normalize();
    let frame = DQuat::from_mat3(&DMat3::from_cols(x_dir, up, z)).normalize();
    let oak_density = densities_of(w).material("oak_green").expect("oak row").density;
    Frame0 { ada, centre, up, east, north, x_dir, z, frame, oak_density }
}

fn forge_of(
    f0: &Frame0,
    slab: EntityId,
    crucible: EntityId,
    bed: EntityId,
    lower: EntityId,
    upper: EntityId,
    bag: EntityId,
    nozzle: EntityId,
    hinge: DVec3,
) -> Forge {
    Forge {
        ada: f0.ada,
        slab,
        crucible,
        bed,
        upper,
        lower,
        bag,
        nozzle,
        hinge,
        frame: f0.frame,
        axis: f0.z,
        east: f0.east,
        north: f0.north,
        up: f0.up,
        res_upper: None,
        res_nozzle: None,
        stone: None,
        flap: None,
    }
}

/// Single bellows on its hearth (joined) or with the hearth beyond
/// nozzle reach (unjoined arm).
pub(super) fn stage_forge(joined: bool) -> (ServerWorld, Forge) {
    stage_forge_sized(joined, NOZZLE_SIZE)
}

pub(super) fn stage_forge_sized(joined: bool, nozzle_size: DVec3) -> (ServerWorld, Forge) {
    let mut w = world();
    let f0 = frame0(&mut w);
    let feet = w.ground_under(f0.centre + f0.east * if joined { 0.85 } else { 2.75 });
    let (slab, crucible, bed, slab_top) = build_hearth(&mut w, f0.ada, feet, f0.up, f0.east, f0.north);
    let hinge = if joined {
        slab_top + f0.east * 0.05 + f0.up * 0.39
    } else {
        w.ground_under(f0.centre + f0.east * 1.15) + f0.up * 0.42
    };
    let nozzle_at = if joined {
        slab_top + f0.east * 0.095 + f0.up * (nozzle_size.y / 2.0)
    } else {
        hinge + f0.east * 0.045
    };
    let (lower, upper, bag, nozzle) = build_bellows(
        &mut w, hinge, f0.frame, f0.z, f0.x_dir, f0.up, f0.oak_density, nozzle_size, nozzle_at,
    );
    settle(&mut w, f0.ada, 120);
    let f = forge_of(&f0, slab, crucible, bed, lower, upper, bag, nozzle, hinge);
    (w, f)
}

/// Pump bellows feeding a weighted reservoir bellows feeding the
/// hearth (the great-bellows build): pump hinge above the home
/// ground, reservoir hinge over the slab, stone on the reservoir's
/// free board, reservoir nozzle standing on the slab at its hinge.
/// The pump nozzle piece bridges pump hinge to reservoir bag.
pub(super) fn stage_forge_reservoir() -> (ServerWorld, Forge) {
    stage_forge_reservoir_sized(RES_NOZZLE_SIZE)
}

pub(super) fn stage_forge_reservoir_sized(res_nozzle_size: DVec3) -> (ServerWorld, Forge) {
    let mut w = world();
    let f0 = frame0(&mut w);
    let feet = w.ground_under(f0.centre + f0.east * 1.9);
    let (slab, crucible, bed, slab_top) = build_hearth(&mut w, f0.ada, feet, f0.up, f0.east, f0.north);
    let hinge_res = slab_top + f0.east * 0.05 + f0.up * 0.39;
    let res_nozzle_at = slab_top + f0.east * 0.095 + f0.up * (res_nozzle_size.y / 2.0);
    let (res_lower, res_upper, res_bag, res_nozzle) = build_bellows(
        &mut w, hinge_res, f0.frame, f0.z, f0.x_dir, f0.up, f0.oak_density, res_nozzle_size, res_nozzle_at,
    );
    let _ = res_lower;
    let _ = res_bag;
    // Stone weighting the reservoir board at its centre station.
    let stone_c = hinge_res + f0.x_dir * (BOARD_L / 2.0)
        + f0.up * (BOARD_THICK + 0.055 - 0.002);
    let stone = box_solid(
        &mut w,
        DVec3::new(0.14, 0.055, 0.14),
        "oak_green",
        f0.oak_density,
        stone_c,
        f0.frame,
    );
    let hinge_pump = hinge_res + f0.x_dir * 0.85;
    let pump_nozzle_at = hinge_pump - f0.x_dir * 0.045;
    let (lower, upper, bag, nozzle) = build_bellows(
        &mut w, hinge_pump, f0.frame, f0.z, f0.x_dir, f0.up, f0.oak_density,
        PUMP_NOZZLE_SIZE, pump_nozzle_at,
    );
    // Leather inlet flap at the pump-nozzle / reservoir-bag junction
    // (clamped sheet): seals the reservoir against backflow on the
    // pump's intake stroke.
    let flap_piece = Piece::solid(
        "leather",
        900.0,
        Form::Block {
            size: DVec3::new(0.08, 0.004, 0.08),
        },
    );
    let flap_item = Item::Piece(flap_piece, vec![]);
    let mut flap_body = body_of(
        &flap_item,
        hinge_pump - f0.x_dir * 0.13 - f0.up * 0.0215,
        w.items.densities.as_ref(),
    );
    flap_body.structure.orientation[0] = f0.frame;
    let flap = w.add_unlifted(flap_body);
    clamp_body(&mut w, flap);
    w.items.bodies.insert(flap, flap_item);
    settle(&mut w, f0.ada, 120);
    let mut f = forge_of(&f0, slab, crucible, bed, lower, upper, bag, nozzle, hinge_pump);
    f.res_upper = Some(res_upper);
    f.res_nozzle = Some(res_nozzle);
    f.stone = Some(stone);
    f.flap = Some(flap);
    (w, f)
}
