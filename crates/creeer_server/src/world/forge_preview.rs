//! Playable G3.3 raw-matter forge clearing (`creeer_client --forge-preview`):
//! stages ONLY real physical matter with pack-derived densities and zero
//! prebuilt machines or magic hot-site bindings (LAWS 1, 2, 6, 7).
//!
//! Layout on a settled flat basalt pad in front of the player's spawn:
//! - U-shaped open-front hearth (fired-clay floor slab, granite walls with a
//!   west tuyere gap), charcoal bulk bed + three charcoal lumps, hollow
//!   fired-clay crucible, hollow bar & tool-head moulds, raw copper/iron ore;
//! - West side: two spruce planks, spruce-bast hinge cordage, leather hide
//!   sheet, and hollow fired-clay nozzle for hand-assembling a bellows;
//! - Front-centre: hardened steel striker, chert cobble, dry spruce tinder.

use super::hot_site_seat::heap_half;
use super::item_bodies::body_of;
use super::solids::body_for_solid;
use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::{FaceSurface, SolidBody, shapes};
use creeer_terrain::geology::deposits::tangent_frame;

const AMBIENT_K: f64 = 293.15;
const PAD_SIZE: DVec3 = DVec3::new(2.04, 0.06, 1.50);
const STAND_SOUTH_M: f64 = 1.10;
const PAD_NORTH_M: f64 = 1.80;

/// Entity ids and local tangent frame of the staged forge clearing.
#[derive(Clone, Debug, PartialEq)]
pub struct ForgeSite {
    pub pad: EntityId,
    pub hearth_floor: EntityId,
    pub wall_back: EntityId,
    pub wall_east: EntityId,
    pub wall_west_back: EntityId,
    pub wall_west_front: EntityId,
    pub charcoal_bed: EntityId,
    pub charcoal_lumps: [EntityId; 3],
    pub crucible: EntityId,
    pub bar_mould: EntityId,
    pub head_mould: EntityId,
    pub copper_ore: EntityId,
    pub iron_ore: EntityId,
    pub plank_a: EntityId,
    pub plank_b: EntityId,
    pub bast_cord: EntityId,
    pub leather: EntityId,
    pub nozzle: EntityId,
    pub striker: EntityId,
    pub flint_cobble: EntityId,
    pub tinder: EntityId,
    pub ground: DVec3,
    pub east: DVec3,
    pub north: DVec3,
    pub stand: DVec3,
}

impl ForgeSite {
    /// Converts a pad-local offset `(east, up, north)` (m) into world space.
    pub fn at(&self, x: f64, y: f64, z: f64) -> DVec3 {
        self.ground + self.east * x + self.up() * y + self.north * z
    }

    /// Radial up at the pad centre.
    pub fn up(&self) -> DVec3 {
        self.ground.normalize()
    }

    /// Every raw physical piece staged at the site (excluding the basalt pad).
    pub fn staged_items(&self) -> Vec<(&'static str, EntityId)> {
        vec![
            ("hearth_floor", self.hearth_floor),
            ("wall_back", self.wall_back),
            ("wall_east", self.wall_east),
            ("wall_west_back", self.wall_west_back),
            ("wall_west_front", self.wall_west_front),
            ("charcoal_bed", self.charcoal_bed),
            ("charcoal_lump_0", self.charcoal_lumps[0]),
            ("charcoal_lump_1", self.charcoal_lumps[1]),
            ("charcoal_lump_2", self.charcoal_lumps[2]),
            ("crucible", self.crucible),
            ("bar_mould", self.bar_mould),
            ("head_mould", self.head_mould),
            ("copper_ore", self.copper_ore),
            ("iron_ore", self.iron_ore),
            ("plank_a", self.plank_a),
            ("plank_b", self.plank_b),
            ("bast_cord", self.bast_cord),
            ("leather", self.leather),
            ("nozzle", self.nozzle),
            ("striker", self.striker),
            ("flint_cobble", self.flint_cobble),
            ("tinder", self.tinder),
        ]
    }
}

fn frame_quat(east: DVec3, up: DVec3, north: DVec3) -> DQuat {
    DQuat::from_mat3(&DMat3::from_cols(east, up, north)).normalize()
}

fn density_of(w: &ServerWorld, mat: &str) -> f64 {
    w.items
        .densities
        .as_ref()
        .and_then(|d| d.of(mat))
        .unwrap_or_else(|| panic!("pack missing density for `{mat}`"))
}

fn solid_box(
    w: &mut ServerWorld,
    size: DVec3,
    mat: &str,
    surf: FaceSurface,
    centre: DVec3,
    turn: DQuat,
) -> EntityId {
    let rho = density_of(w, mat);
    let cell = shapes::cell_box(DVec3::ZERO, size * 0.5, surf).expect("box cell");
    let grain = w
        .items
        .densities
        .as_ref()
        .is_some_and(|d| d.is_wood(mat))
        .then_some(
            match (size.x >= size.y, size.x >= size.z, size.y >= size.z) {
                (true, true, _) => DVec3::X,
                (_, _, true) => DVec3::Y,
                _ => DVec3::Z,
            },
        );
    let mut solid = SolidBody::from_cells(vec![cell], mat, rho, grain);
    let shift = solid.recenter();
    let d = w.items.densities.as_ref();
    let body = body_for_solid(&solid, centre + turn * shift, turn, d).expect("solid body");
    let id = w.add_unlifted(body);
    w.solids.bodies.insert(id, solid);
    id
}

fn raw_piece(
    w: &mut ServerWorld,
    mat: &str,
    form: Form,
    wall: f64,
    centre: DVec3,
    turn: DQuat,
) -> EntityId {
    let mut piece = Piece::solid(mat, density_of(w, mat), form);
    piece.wall = wall;
    let item = Item::Piece(piece, Vec::new());
    let mut body = body_of(&item, centre, w.items.densities.as_ref());
    body.structure.orientation[0] = turn;
    let id = w.add_unlifted(body);
    w.items.bodies.insert(id, item);
    id
}

fn pick_flat_patch(w: &ServerWorld, origin: DVec3, east: DVec3, north: DVec3) -> DVec3 {
    let (hx, hz) = (PAD_SIZE.x * 0.5, PAD_SIZE.z * 0.5);
    let mut best = w.ground_under(origin + north * PAD_NORTH_M);
    let mut flattest = f64::INFINITY;
    for dn in [1.2, 1.8, 2.4] {
        for de in [-0.6, 0.0, 0.6] {
            let c = w.ground_under(origin + north * dn + east * de);
            let u = c.normalize();
            let (e, n) = tangent_frame(u);
            let hs = [(-hx, -hz), (hx, -hz), (-hx, hz), (hx, hz)]
                .map(|(x, z)| (w.ground_under(c + e * x + n * z) - c).dot(u));
            let range = hs.iter().copied().fold(f64::MIN, f64::max)
                - hs.iter().copied().fold(f64::MAX, f64::min);
            if range < flattest {
                (flattest, best) = (range, c);
            }
        }
    }
    best
}

impl ServerWorld {
    /// Stages the raw-matter G3.3 forge clearing at the flattest patch near
    /// spawn, settles it flat, moves spawn in front of the hearth, and returns
    /// the [`ForgeSite`] layout.
    pub fn prepare_forge_preview(&mut self) -> ForgeSite {
        self.creative = true;
        let (origin, up0) = (self.spawn, self.spawn.normalize());
        let (east0, north0) = tangent_frame(up0);
        let patch = pick_flat_patch(self, origin, east0, north0);
        let up_p = patch.normalize();
        let (east_p, north_p) = tangent_frame(up_p);
        let pad_c = patch - up_p * (PAD_SIZE.y * 0.5);
        let pad_item = Item::Piece(
            Piece::solid(
                "basalt",
                density_of(self, "basalt"),
                Form::Block { size: PAD_SIZE },
            ),
            Vec::new(),
        );
        let pad = self.add_item(pad_item, pad_c, false);
        if let Some(i) = self.index(pad) {
            let b = &mut self.world.bodies[i];
            b.structure.position[0] = pad_c;
            b.structure.orientation[0] = frame_quat(east_p, up_p, north_p);
            b.solver.reset_history(&b.structure);
        }
        for _ in 0..120 {
            self.step();
        }
        let (ground, east, up, north) = {
            let s = &self.world.bodies[self.index(pad).expect("pad")].structure;
            let t = s.orientation[0];
            let u = t * DVec3::Y;
            (
                s.position[0] + u * (PAD_SIZE.y * 0.5),
                t * DVec3::X,
                u,
                t * DVec3::Z,
            )
        };
        let q = frame_quat(east, up, north);
        let at = |x: f64, y: f64, z: f64| ground + east * x + up * y + north * z;
        let (nat, cut) = (FaceSurface::Natural, FaceSurface::CutWood);

        // 1. Hearth enclosure (open front) + charcoal bed & loose lumps.
        let fl = DVec3::new(0.56, 0.04, 0.56);
        let hearth_floor = solid_box(self, fl, "fired_clay", nat, at(0.0, fl.y * 0.5, 0.0), q);
        let wb = DVec3::new(0.56, 0.14, 0.10);
        let wall_back = solid_box(self, wb, "granite", nat, at(0.0, wb.y * 0.5, 0.35), q);
        let we = DVec3::new(0.10, 0.14, 0.52);
        let wall_east = solid_box(self, we, "granite", nat, at(0.35, we.y * 0.5, 0.0), q);
        let ww = DVec3::new(0.10, 0.14, 0.20);
        let wall_west_back = solid_box(self, ww, "granite", nat, at(-0.35, ww.y * 0.5, 0.16), q);
        let wall_west_front = solid_box(self, ww, "granite", nat, at(-0.35, ww.y * 0.5, -0.16), q);

        let char_row = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.material("charcoal_wood"))
            .expect("charcoal_wood row")
            .clone();
        let mut bed_bulk = Bulk::of(&char_row, 0.50, AMBIENT_K);
        bed_bulk.grain = 0.0;
        let bed_h = heap_half(&bed_bulk).y;
        let bed_item = Item::Bulk(bed_bulk);
        let mut bed_body = body_of(
            &bed_item,
            at(0.0, fl.y + bed_h + 0.002, 0.05),
            self.items.densities.as_ref(),
        );
        bed_body.structure.orientation[0] = q;
        let charcoal_bed = self.add_unlifted(bed_body);
        self.items.bodies.insert(charcoal_bed, bed_item);

        let ls = DVec3::new(0.06, 0.045, 0.05);
        let charcoal_lumps = [-0.11, 0.0, 0.11].map(|dx| {
            solid_box(
                self,
                ls,
                "charcoal_wood",
                nat,
                at(dx, fl.y + ls.y * 0.5 + 0.002, -0.20),
                q,
            )
        });

        // 2. Crucible, bar & tool-head moulds, raw copper/iron ore lumps.
        let cs = DVec3::splat(0.09);
        let crucible = raw_piece(
            self,
            "fired_clay",
            Form::Block { size: cs },
            0.008,
            at(0.54, cs.y * 0.5, 0.14),
            q,
        );
        let bs = DVec3::new(0.16, 0.05, 0.06);
        let bar_mould = raw_piece(
            self,
            "fired_clay",
            Form::Block { size: bs },
            0.008,
            at(0.56, bs.y * 0.5, -0.04),
            q,
        );
        let hs = DVec3::new(0.14, 0.06, 0.11);
        let head_mould = raw_piece(
            self,
            "fireclay",
            Form::Block { size: hs },
            0.009,
            at(0.55, hs.y * 0.5, -0.21),
            q,
        );
        let os = DVec3::new(0.11, 0.08, 0.09);
        let copper_ore = raw_piece(
            self,
            "oxide copper ore",
            Form::Lump { size: os },
            0.0,
            at(0.53, os.y * 0.5, 0.30),
            q,
        );
        let iron_ore = raw_piece(
            self,
            "banded iron formation",
            Form::Lump { size: os },
            0.0,
            at(0.71, os.y * 0.5, 0.30),
            q,
        );

        // 3. Bellows raw parts: planks, bast cord, leather hide, clay nozzle.
        let ps = DVec3::new(0.22, 0.025, 0.48);
        let plank_a = solid_box(self, ps, "spruce_c24", cut, at(-0.56, ps.y * 0.5, 0.12), q);
        let plank_b = solid_box(self, ps, "spruce_c24", cut, at(-0.84, ps.y * 0.5, 0.12), q);
        let crd = DVec3::new(0.45, 0.004, 0.025);
        let bast_cord = solid_box(
            self,
            crd,
            "spruce_bast",
            nat,
            at(-0.70, crd.y * 0.5, 0.44),
            q,
        );
        let lth = DVec3::new(0.40, 0.010, 0.34);
        let leather = raw_piece(
            self,
            "leather",
            Form::Block { size: lth },
            0.002,
            at(-0.70, lth.y * 0.5, -0.35),
            q,
        );
        let nz = DVec3::new(0.28, 0.045, 0.045);
        let nozzle = raw_piece(
            self,
            "fired_clay",
            Form::Block { size: nz },
            0.006,
            at(-0.27, nz.y * 0.5, -0.39),
            q,
        );

        // 4. Fire-starting kit: hardened steel striker, chert cobble, dry tinder.
        let st = DVec3::new(0.11, 0.022, 0.032);
        let striker = solid_box(
            self,
            st,
            "steel_hardened",
            nat,
            at(0.05, st.y * 0.5, -0.39),
            q,
        );
        let fn_s = DVec3::new(0.09, 0.055, 0.07);
        let flint_cobble = raw_piece(
            self,
            "chert",
            Form::Lump { size: fn_s },
            0.0,
            at(0.22, fn_s.y * 0.5, -0.39),
            q,
        );
        let td = DVec3::new(0.12, 0.025, 0.09);
        let tinder = solid_box(self, td, "spruce_c24", cut, at(0.14, td.y * 0.5, -0.54), q);

        let stand = self.ground_under(ground - north * STAND_SOUTH_M);
        self.set_spawn(stand);
        for _ in 0..30 {
            self.step();
        }
        ForgeSite {
            pad,
            hearth_floor,
            wall_back,
            wall_east,
            wall_west_back,
            wall_west_front,
            charcoal_bed,
            charcoal_lumps,
            crucible,
            bar_mould,
            head_mould,
            copper_ore,
            iron_ore,
            plank_a,
            plank_b,
            bast_cord,
            leather,
            nozzle,
            striker,
            flint_cobble,
            tinder,
            ground,
            east,
            north,
            stand,
        }
    }
}
