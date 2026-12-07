//! Live G3.1 mechanical power showcase (`creeer_client --mech`, ADR-0045):
//! four working stations standing side by side on the spawn clearing, built from real timber
//! frames, real physics bodies, and all eight composable mechanical primitives:
//!
//! 1. **Windmill + Belt Drive + Trip Hammer:** 4-blade wind rotor turning in a 7 m/s breeze,
//!    belted 1.5:1 down to a lower shaft driving a 15 kg trip hammer over a granite anvil.
//! 2. **Geared Hand-Crank Winch Hoist:** Hand crank + 12T→24T (2:1) auto-meshing spur gears
//!    driving a winch drum already hooked to a live 25 kg granite block (hold Click to hoist,
//!    tap winch to lock the red ratchet brake).
//! 3. **Wind-Driven Step-Up Circular Saw:** 4-blade wind rotor + 24T→8T (3:1) step-up gearbox
//!    spinning a circular saw blade at cutting speed beside a spruce timber beam.
//! 4. **Belt-Slip Overload Rig:** Hand-cranked pulley belted at low tension (60 N) to a braked
//!    second shaft — hold Click on the crank to watch the belt glow orange and slip.

use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::message::{MechCommand, MechSpec};
use creeer_physics::structure::Support;
use creeer_terrain::geology::deposits::tangent_frame;

impl ServerWorld {
    /// Prepares the four-station live mechanical showcase east of `self.spawn`.
    /// Returns `(stand, east, north)` for initial camera placement.
    pub fn prepare_mech_showcase(&mut self) -> (DVec3, DVec3, DVec3) {
        self.creative = true;
        let stand = self.spawn;
        let up = stand.normalize();
        let (east, north) = tangent_frame(up);
        // Steady 7 m/s easterly breeze so both wind rotors turn smoothly in real air.
        self.set_wind(east * 7.0);

        let pt = |w: &Self, x: f64, y: f64, h: f64| {
            let g = w.ground_under(stand + east * x + north * y);
            g + g.normalize() * h
        };
        let timber = |w: &mut Self, name: &str, c: DVec3, along: DVec3, up_dir: DVec3| {
            let item = w.kit_named(name)?;
            let id = w.add_item(item, c, false);
            if let Some(i) = w.index(id) {
                let x = along.normalize();
                let y = up_dir.reject_from(x).normalize_or(up);
                let q = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y))).normalize();
                let body = &mut w.world.bodies[i];
                body.structure.position[0] = c;
                body.structure.orientation[0] = q;
                body.structure.set_support(0, Support::Clamped);
                body.solver.reset_history(&body.structure);
            }
            Some(id)
        };
        let frame_gantry = |w: &mut Self, x: f64, y: f64, span: f64, height: f64| {
            let half = 0.5 * span;
            let p1 = pt(w, x, y - half, 0.5 * height);
            let p2 = pt(w, x, y + half, 0.5 * height);
            let top = pt(w, x, y, height);
            timber(w, "stringer", p1, up, east);
            timber(w, "stringer", p2, up, east);
            timber(w, "handrail post", top, north, up);
        };

        // ── Station 1 (y = -3.0): Windmill + Belt Drive + Trip Hammer ───────────────────────
        let y1 = -3.0;
        frame_gantry(self, 5.2, y1, 1.0, 2.9);
        let wm_top = pt(self, 5.2, y1, 3.05);
        let wm_bot = pt(self, 5.2, y1, 1.15);
        // Top rotor axle (id 1), 4 wind blades (id 2), upper pulley (id 3).
        let _ = self.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at: wm_top,
                axis: east,
                radius: 0.06,
                length: 1.1,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 1,
                spec: MechSpec::Blades {
                    count: 4,
                    length: 1.65,
                    chord: 0.32,
                    pitch: 24.0_f64.to_radians(),
                },
                along: -0.45,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 1,
                spec: MechSpec::Pulley { radius: 0.24 },
                along: 0.35,
            },
            None,
        );
        // Lower hammer axle (id 4), lower pulley (id 5), trip hammer cam (id 6) + belt.
        let _ = self.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at: wm_bot,
                axis: east,
                radius: 0.05,
                length: 1.1,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 4,
                spec: MechSpec::Pulley { radius: 0.16 },
                along: 0.35,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 4,
                spec: MechSpec::Cam {
                    lift: 0.38,
                    hammer_mass: 15.0,
                    arm_len: 0.80,
                },
                along: -0.15,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::LinkBelt {
                a: 3,
                b: 5,
                pretension: 450.0,
            },
            None,
        );
        // Granite anvil block sitting free below the trip hammer.
        let _ = self.lay_kit(
            "granite block",
            stand + east * 5.05 + north * (y1 + 0.35),
            east,
        );

        // ── Station 2 (y = -0.3): Geared Hand-Crank Winch Hoisting a 25 kg Granite Block ────
        let y2 = -0.3;
        frame_gantry(self, 4.5, y2, 1.15, 2.25);
        let crank_at = pt(self, 4.5, y2, 1.35);
        // Winch axle sits directly above crank axle at exact pitch sum 0.12 + 0.24 = 0.36 m.
        let winch_at = crank_at + up * 0.36;
        // Input axle (id 7): Hand Crank (id 8) + 12T Spur Gear (id 9).
        let _ = self.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at: crank_at,
                axis: north,
                radius: 0.05,
                length: 1.0,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 7,
                spec: MechSpec::Crank { arm_radius: 0.32 },
                along: -0.45,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 7,
                spec: MechSpec::Gear {
                    radius: 0.12,
                    teeth: 12,
                },
                along: 0.30,
            },
            None,
        );
        // Output winch axle (id 10): 24T Spur Gear (id 11) + Winch Drum (id 12).
        let _ = self.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at: winch_at,
                axis: north,
                radius: 0.05,
                length: 1.0,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 10,
                spec: MechSpec::Gear {
                    radius: 0.24,
                    teeth: 24,
                },
                along: 0.30,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 10,
                spec: MechSpec::Winch {
                    radius: 0.12,
                    max_rope: 8.0,
                },
                along: 0.0,
            },
            None,
        );
        // Real dynamic 25 kg granite block directly beneath the winch drum, already hooked!
        if let Some(block_id) = self.lay_kit("granite block", stand + east * 4.5 + north * y2, east)
        {
            let _ = self.apply_mech(
                &MechCommand::HookWinch {
                    winch: 12,
                    target: Some(block_id),
                },
                None,
            );
        }

        // ── Station 3 (y = +2.3): Wind-Driven 3:1 Step-Up Circular Saw Bench ────────────────
        let y3 = 2.3;
        frame_gantry(self, 5.2, y3, 1.0, 2.65);
        let saw_top = pt(self, 5.2, y3, 2.75);
        let saw_bot = saw_top - up * 0.32; // exact mesh: 0.24 + 0.08 = 0.32 m!
        // Rotor axle (id 13): Wind Blades (id 14) + 24T Gear (id 15).
        let _ = self.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at: saw_top,
                axis: east,
                radius: 0.05,
                length: 0.9,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 13,
                spec: MechSpec::Blades {
                    count: 4,
                    length: 1.45,
                    chord: 0.28,
                    pitch: 22.0_f64.to_radians(),
                },
                along: -0.35,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 13,
                spec: MechSpec::Gear {
                    radius: 0.24,
                    teeth: 24,
                },
                along: 0.30,
            },
            None,
        );
        // Fast saw axle (id 16): 8T Pinion (id 17) + Circular Saw Blade (id 18).
        let _ = self.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at: saw_bot,
                axis: east,
                radius: 0.04,
                length: 0.9,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 16,
                spec: MechSpec::Gear {
                    radius: 0.08,
                    teeth: 8,
                },
                along: 0.30,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 16,
                spec: MechSpec::Saw { radius: 0.28 },
                along: -0.15,
            },
            None,
        );
        let _ = self.lay_kit(
            "deck board",
            stand + east * 5.05 + north * (y3 - 0.55),
            north,
        );

        // ── Station 4 (y = +4.4): Overload Belt-Slip Rig (crank against braked output) ──────
        let y4 = 4.4;
        let slip_a = pt(self, 4.2, y4, 1.15);
        let slip_b = pt(self, 4.2, y4 + 1.1, 1.15);
        timber(self, "handrail post", pt(self, 4.2, y4, 0.55), up, east);
        timber(
            self,
            "handrail post",
            pt(self, 4.2, y4 + 1.1, 0.55),
            up,
            east,
        );
        // Input axle (id 19): Crank (id 20) + Pulley (id 21).
        let _ = self.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at: slip_a,
                axis: east,
                radius: 0.045,
                length: 0.7,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 19,
                spec: MechSpec::Crank { arm_radius: 0.30 },
                along: -0.30,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 19,
                spec: MechSpec::Pulley { radius: 0.18 },
                along: 0.15,
            },
            None,
        );
        // Output braked axle (id 22): Pulley (id 23) + locked brake.
        let _ = self.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at: slip_b,
                axis: east,
                radius: 0.045,
                length: 0.7,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::Attach {
                axle: 22,
                spec: MechSpec::Pulley { radius: 0.18 },
                along: 0.15,
            },
            None,
        );
        let _ = self.apply_mech(
            &MechCommand::LinkBelt {
                a: 21,
                b: 23,
                pretension: 60.0,
            },
            None,
        );
        let _ = self.apply_mech(&MechCommand::ToggleBrake(22), None);

        // Spare parts nearby for experimenting with `Tab`.
        let _ = self.lay_kit("granite block", stand + east * 2.5 + north * -1.8, east);
        let _ = self.lay_kit("stringer", stand + east * 2.2 + north * 2.2, north);
        let _ = self.lay_kit("crate", stand + east * 2.4 + north * 0.8, east);
        let _: Option<EntityId> = None;
        (stand, east, north)
    }
}
