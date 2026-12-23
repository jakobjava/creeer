//! Playable G3.3 mechanical sawmill & drivetrain clearing (`creeer_client --sawmill-preview`):
//! stages real physical matter with pack-derived densities, an anchored built timber frame
//! carrying bearings, horizontal shafts, meshed 24T→8T wooden spur gears, a 2:1 leather belt
//! drive, a hand crank, and a circular steel sawblade (`MechSpec::Saw`, GS-13) standing out of a
//! sloping split bed that timber slides down into it (ADR-0126; LAWS 1, 2, 6, 7).

#[path = "sawmill_preview_stage.rs"]
pub(crate) mod stage;

use super::item_bodies::body_of;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{MechCommand, MechSpec};
use creeer_sim::items::{Form, Item, Piece};
use creeer_sim::solid::FaceSurface;
use creeer_terrain::geology::deposits::tangent_frame;
use stage::{PAD_SIZE, build_frame, density_of, frame_quat, pick_flat_patch, solid_box, tool_item};

const STAND_SOUTH_M: f64 = 1.45;
/// Height of the bed's surface in the blade's upper half above the basalt pad (m).
pub const TABLE_TOP_Y: f64 = 0.90;
/// Horizontal shaft axis height above the basalt pad (m).
pub const SHAFT_Y: f64 = 0.80;
/// Circular steel sawblade outer radius (m): tip reaches `SHAFT_Y + SAW_RADIUS = 1.02 m`.
pub const SAW_RADIUS: f64 = 0.22;
pub const SAW_KERF: f64 = 0.004;
pub const SAW_PITCH: f64 = 0.008;
/// The sloping bed (ADR-0126): timber laid on it above the blade slides down into the teeth
/// by its own weight. Steeper than sawn spruce rests on sawn spruce (friction 0.5: 27°), and
/// its surface passes this far off the shaft's axis (m, out of the bed): the teeth meet a cant
/// half way up its face, so its weight neither tips it over the blade nor lifts it.
pub const BED_SLOPE_DEG: f64 = 60.0;
pub const BED_OFF: f64 = -0.04;

/// Entity ids, mechanical part ids, and local tangent frame of the staged sawmill clearing.
#[derive(Clone, Debug, PartialEq)]
pub struct SawmillSite {
    pub pad: EntityId,
    pub frame_parts: Vec<EntityId>,
    pub frame_host: EntityId,
    pub crank_axle: u32,
    pub crank_id: u32,
    pub gear_drive_id: u32,
    pub mid_axle: u32,
    pub gear_pinion_id: u32,
    pub pulley_drive_id: u32,
    pub saw_axle: u32,
    pub pulley_saw_id: u32,
    pub saw_id: u32,
    pub belt_id: u32,
    pub cant_a: EntityId,
    pub cant_b: EntityId,
    pub log_billet: EntityId,
    pub granite_block: EntityId,
    pub bow_saw: EntityId,
    pub broad_axe: EntityId,
    pub maul: EntityId,
    pub ground: DVec3,
    pub east: DVec3,
    pub north: DVec3,
    pub stand: DVec3,
}

impl SawmillSite {
    /// Converts a pad-local offset `(east, up, north)` (m) into world space.
    pub fn at(&self, x: f64, y: f64, z: f64) -> DVec3 {
        self.ground + self.east * x + self.up() * y + self.north * z
    }
    /// Radial up at the pad centre.
    pub fn up(&self) -> DVec3 {
        self.ground.normalize()
    }
    /// Sawblade centre in world space.
    pub fn saw_centre(&self) -> DVec3 {
        self.at(0.52, SHAFT_Y, 0.08)
    }
    /// The point `up_slope` (m) up the bed from the blade's shaft, `above` its surface and
    /// `along` the shaft from the blade; and the turn of a thing lying square on the bed.
    pub fn on_bed(&self, up_slope: f64, above: f64, along: f64) -> (DVec3, DQuat) {
        let (up_bed, out) = stage::bed_axes(self.east, self.up());
        let at = up_bed * up_slope + out * (BED_OFF + above) + self.north * along;
        (
            self.saw_centre() + at,
            stage::bed_turn(self.east, self.up(), self.north),
        )
    }
    /// Every unanchored raw stock piece and comparison hand tool staged at the site.
    pub fn free_items(&self) -> Vec<(&'static str, EntityId)> {
        vec![
            ("cant_a", self.cant_a),
            ("cant_b", self.cant_b),
            ("log_billet", self.log_billet),
            ("granite_block", self.granite_block),
            ("bow_saw", self.bow_saw),
            ("broad_axe", self.broad_axe),
            ("maul", self.maul),
        ]
    }
}

fn last_part_id(w: &ServerWorld) -> u32 {
    w.mech.world.parts().map(|p| p.id).max().unwrap_or(0)
}

impl ServerWorld {
    /// Stages the playable G3.3 sawmill & drivetrain clearing on a settled flat basalt pad,
    /// moves spawn directly in front of the crank and saw table, and returns [`SawmillSite`].
    pub fn prepare_sawmill_preview(&mut self) -> SawmillSite {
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
        let (frame_parts, frame_host) = build_frame(self, ground, east, up, north, q);

        let mount = |w: &mut Self, x: f64, z: f64, length: f64| -> u32 {
            let cmd = MechCommand::MountAxle {
                host: Some(frame_host),
                at: at(x, SHAFT_Y, z),
                // (South: cranked forward, the teeth meet what lies on the bed going down.)
                axis: -north,
                radius: 0.045,
                length,
            };
            w.apply_mech(&cmd, None).expect("mount axle");
            last_part_id(w)
        };
        let attach = |w: &mut Self, axle: u32, spec: MechSpec, along: f64| -> u32 {
            w.apply_mech(
                &MechCommand::Attach {
                    axle,
                    spec,
                    along: -along,
                },
                None,
            )
            .expect("attach");
            last_part_id(w)
        };
        // 3-shaft step-up drivetrain: 24T→8T spur gears (3:1) + 0.16→0.08 belt (2:1) = 6:1.
        let crank_axle = mount(self, -0.32, 0.20, 0.88);
        let crank_id = attach(
            self,
            crank_axle,
            MechSpec::Crank { arm_radius: 0.28 },
            -0.38,
        );
        let gear_drive_id = attach(
            self,
            crank_axle,
            MechSpec::Gear {
                radius: 0.24,
                teeth: 24,
            },
            0.06,
        );
        let mid_axle = mount(self, 0.00, 0.20, 0.88);
        let gear_pinion_id = attach(
            self,
            mid_axle,
            MechSpec::Gear {
                radius: 0.08,
                teeth: 8,
            },
            0.06,
        );
        let pulley_drive_id = attach(self, mid_axle, MechSpec::Pulley { radius: 0.16 }, 0.28);
        let saw_axle = mount(self, 0.52, 0.18, 0.90);
        let pulley_saw_id = attach(self, saw_axle, MechSpec::Pulley { radius: 0.08 }, 0.30);
        let saw_id = attach(
            self,
            saw_axle,
            MechSpec::Saw {
                radius: SAW_RADIUS,
                kerf: SAW_KERF,
                pitch: SAW_PITCH,
                head_material: "steel_hardened".into(),
            },
            -0.10,
        );
        self.apply_mech(
            &MechCommand::LinkBelt {
                a: pulley_drive_id,
                b: pulley_saw_id,
                pretension: 480.0,
            },
            None,
        )
        .expect("link belt");
        let belt_id = self.mech.world.belts().map(|b| b.id).max().unwrap_or(1);

        // Raw debarked spruce stock, granite block (GS-13 non-wood), and comparison tools.
        let (cut, nat) = (FaceSurface::CutWood, FaceSurface::Natural);
        let cant_sz = DVec3::new(0.10, 0.08, 0.72);
        let cant_a = solid_box(
            self,
            cant_sz,
            "spruce_c24",
            cut,
            at(0.75, 0.04, -0.63),
            q,
            false,
        );
        let cant_b = solid_box(
            self,
            cant_sz,
            "spruce_c24",
            cut,
            at(0.93, 0.04, -0.63),
            q,
            false,
        );
        let log_item = Item::Piece(
            Piece::solid(
                "spruce_c24",
                density_of(self, "spruce_c24"),
                Form::Rod {
                    radius: 0.09,
                    length: 0.78,
                },
            ),
            Vec::new(),
        );
        let mut log_body = body_of(
            &log_item,
            at(-1.155, 0.09, 0.66),
            self.items.densities.as_ref(),
        );
        log_body.structure.orientation[0] = q;
        log_body.solver.reset_history(&log_body.structure);
        let log_billet = self.add_unlifted(log_body);
        self.items.bodies.insert(log_billet, log_item);
        let granite_block = solid_box(
            self,
            DVec3::new(0.22, 0.14, 0.24),
            "granite",
            nat,
            at(1.05, 0.07, 0.72),
            q,
            false,
        );
        let pad_f = (ground, east, up);
        let bow_saw = tool_item(self, "bow_saw", pad_f, (-0.46, -0.50), q);
        let broad_axe = tool_item(self, "broad_axe", pad_f, (-0.46, -0.86), q);
        let maul = tool_item(
            self,
            "maul",
            pad_f,
            (-1.02, -0.25),
            frame_quat(north, up, -east),
        );

        let stand = self.ground_under(ground - north * STAND_SOUTH_M);
        self.set_spawn(stand);
        for _ in 0..30 {
            self.step();
        }
        SawmillSite {
            pad,
            frame_parts,
            frame_host,
            crank_axle,
            crank_id,
            gear_drive_id,
            mid_axle,
            gear_pinion_id,
            pulley_drive_id,
            saw_axle,
            pulley_saw_id,
            saw_id,
            belt_id,
            cant_a,
            cant_b,
            log_billet,
            granite_block,
            bow_saw,
            broad_axe,
            maul,
            ground,
            east,
            north,
            stand,
        }
    }
}
