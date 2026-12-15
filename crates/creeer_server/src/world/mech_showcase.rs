//! Live G3.1 mechanical power showcase (`creeer_client --mech`, ADR-0045):
//! four working stations standing side by side on the spawn clearing, built from real timber
//! frames, real physics bodies, and all eight composable mechanical primitives:
//!
//! 1. **Windmill + Belt Drive + Trip Hammer:** 4-blade wind rotor turning in a 7 m/s breeze,
//!    belted 1.5:1 down to a lower shaft driving a 15 kg trip hammer striking a granite anvil.
//! 2. **Geared Hand-Crank Winch Hoist:** Chest-high hand crank facing the player + 12T→24T (2:1)
//!    auto-meshing spur gears driving a winch drum hooked to a live 25 kg granite block (hold
//!    Left Click on the crank to hoist UP; click the winch drum to lock its red ratchet brake).
//! 3. **Wind-Driven Circular Sawbench:** 4-blade wind rotor + 24T→8T (3:1) step-up gearbox belted
//!    down to a waist-high timber sawbench spinning a toothed steel saw blade at cutting speed.
//! 4. **Belt-Slip Overload Rig:** Hand-cranked pulley belted at low tension (60 N) to a braked
//!    second shaft — hold Click on the crank to watch the 3D leather belt glow orange and slip.

use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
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
                body.solver.refactor(&body.structure);
                body.solver.reset_history(&body.structure);
            }
            Some(id)
        };
        let gantry = |w: &mut Self, x: f64, y: f64, span: f64, h: f64| {
            timber(w, "stringer", pt(w, x, y - 0.5 * span, 0.5 * h), up, east);
            timber(w, "stringer", pt(w, x, y + 0.5 * span, 0.5 * h), up, east);
            timber(w, "handrail post", pt(w, x, y, h), north, up);
        };
        let axle = |w: &mut Self, at: DVec3, axis: DVec3, radius: f64, length: f64| {
            let _ = w.apply_mech(
                &MechCommand::MountAxle {
                    host: None,
                    at,
                    axis,
                    radius,
                    length,
                },
                None,
            );
        };
        let attach = |w: &mut Self, aid: u32, spec: MechSpec, along: f64| {
            let _ = w.apply_mech(
                &MechCommand::Attach {
                    axle: aid,
                    spec,
                    along,
                },
                None,
            );
        };
        let belt = |w: &mut Self, a: u32, b: u32, pretension: f64| {
            let _ = w.apply_mech(&MechCommand::LinkBelt { a, b, pretension }, None);
        };

        // ── Station 1 (y = -3.4): Windmill + Belt Drive + Trip Hammer over Granite Anvil ────
        let y1 = -3.4;
        gantry(self, 5.4, y1, 1.0, 2.85);
        axle(self, pt(self, 5.4, y1, 2.95), east, 0.06, 1.1); // id 1
        attach(
            self,
            1,
            MechSpec::Blades {
                count: 4,
                length: 1.55,
                chord: 0.32,
                pitch: 24.0_f64.to_radians(),
            },
            -0.46,
        ); // id 2
        attach(self, 1, MechSpec::Pulley { radius: 0.24 }, 0.36); // id 3
        axle(self, pt(self, 5.4, y1, 0.92), east, 0.05, 1.1); // id 4
        attach(self, 4, MechSpec::Pulley { radius: 0.16 }, 0.36); // id 5
        attach(
            self,
            4,
            MechSpec::Cam {
                lift: 0.34,
                hammer_mass: 15.0,
                arm_len: 0.72,
                head_material: "steel_hardened".into(),
            },
            -0.15,
        ); // id 6
        belt(self, 3, 5, 450.0);
        let _ = self.lay_kit("granite block", stand + east * 5.25 + north * y1, east);

        // ── Station 2 (y = -0.2): Geared Hand-Crank Winch Hoisting a 25 kg Granite Block ────
        let y2 = -0.2;
        gantry(self, 4.5, y2, 1.15, 2.20);
        let crank_at = pt(self, 4.5, y2, 1.18);
        // Opposite axes (east vs -east) at exact mesh sum 0.36 m: Left Click (+1) hoists UP!
        axle(self, crank_at, east, 0.05, 1.0); // id 7
        attach(self, 7, MechSpec::Crank { arm_radius: 0.32 }, -0.52); // id 8
        attach(
            self,
            7,
            MechSpec::Gear {
                radius: 0.12,
                teeth: 12,
            },
            0.28,
        ); // id 9
        axle(self, crank_at + up * 0.36, -east, 0.05, 1.0); // id 10
        attach(
            self,
            10,
            MechSpec::Gear {
                radius: 0.24,
                teeth: 24,
            },
            -0.28,
        ); // id 11
        attach(
            self,
            10,
            MechSpec::Winch {
                radius: 0.12,
                max_rope: 3.4,
            },
            0.0,
        ); // id 12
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

        // ── Station 3 (y = +2.8): Wind-Driven 3:1 Step-Up Waist-High Circular Sawbench ─────
        let y3 = 2.8;
        gantry(self, 5.4, y3, 1.05, 2.90);
        timber(self, "deck board", pt(self, 5.2, y3 - 0.35, 0.88), east, up);
        timber(self, "deck board", pt(self, 5.2, y3 + 0.35, 0.88), east, up);
        let saw_top = pt(self, 5.4, y3, 2.95);
        axle(self, saw_top, east, 0.055, 1.0); // id 13
        attach(
            self,
            13,
            MechSpec::Blades {
                count: 4,
                length: 1.45,
                chord: 0.30,
                pitch: 22.0_f64.to_radians(),
            },
            -0.45,
        ); // id 14
        attach(
            self,
            13,
            MechSpec::Gear {
                radius: 0.24,
                teeth: 24,
            },
            0.32,
        ); // id 15
        axle(self, saw_top - up * 0.32, east, 0.04, 0.95); // id 16 (mesh 0.24+0.08)
        attach(
            self,
            16,
            MechSpec::Gear {
                radius: 0.08,
                teeth: 8,
            },
            0.32,
        ); // id 17
        attach(self, 16, MechSpec::Pulley { radius: 0.16 }, 0.05); // id 18
        axle(self, pt(self, 5.4, y3, 0.90), east, 0.04, 0.95); // id 19 (waist-high saw arbor)
        attach(self, 19, MechSpec::Pulley { radius: 0.16 }, 0.05); // id 20
        // 560 mm mill blade: ~4 mm kerf (plate plus tooth set).
        attach(
            self,
            19,
            MechSpec::Saw {
                radius: 0.28,
                kerf: 0.004,
                pitch: 0.008,
                head_material: "steel_hardened".into(),
            },
            -0.24,
        ); // id 21
        belt(self, 18, 20, 420.0);

        // ── Station 4 (y = +5.2): Overload Belt-Slip Rig (crank against braked output) ──────
        let y4 = 5.2;
        timber(self, "handrail post", pt(self, 4.2, y4, 0.55), up, east);
        timber(
            self,
            "handrail post",
            pt(self, 4.2, y4 + 1.1, 0.55),
            up,
            east,
        );
        axle(self, pt(self, 4.2, y4, 1.15), east, 0.045, 0.7); // id 22
        attach(self, 22, MechSpec::Crank { arm_radius: 0.30 }, -0.35); // id 23
        attach(self, 22, MechSpec::Pulley { radius: 0.18 }, 0.15); // id 24
        axle(self, pt(self, 4.2, y4 + 1.1, 1.15), east, 0.045, 0.7); // id 25
        attach(self, 25, MechSpec::Pulley { radius: 0.18 }, 0.15); // id 26
        belt(self, 24, 26, 60.0);
        let _ = self.apply_mech(&MechCommand::ToggleBrake(25), None);

        // Spare parts nearby for experimenting with `Tab`, Stone-Age riving (`X`/`Y`), and Station 3 sawmill.
        let _ = self.lay_kit("granite block", stand + east * 2.5 + north * -1.8, east);
        let _ = self.lay_kit("stringer", stand + east * 2.2 + north * 2.2, north);
        let _ = self.lay_kit("crate", stand + east * 2.4 + north * 0.8, east);
        self.lay_lumber_demo(stand + east * 3.1 + north * 2.55, north, up);
        (stand, east, north)
    }

    /// Places a debarked spruce log billet and a knapped flint flake near Station 3 so the player
    /// can test Stone-Age riving/hewing/shaving/slabbing (`X`/`Y`) or feed the log into the sawmill.
    fn lay_lumber_demo(&mut self, at: DVec3, along: DVec3, up: DVec3) {
        use creeer_sim::items::{Edge, Form, Item, Piece};
        let rho = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.of("spruce_green"))
            .unwrap_or(550.0);
        let log = Item::Piece(
            Piece::solid(
                "spruce_green",
                rho,
                Form::Rod {
                    radius: 0.12,
                    length: 1.45,
                },
            ),
            Vec::new(),
        );
        let id = self.add_item(log, at, true);
        if let Some(i) = self.index(id) {
            let x = along.normalize();
            let y = up.reject_from(x).normalize_or(up);
            let q = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y))).normalize();
            let b = &mut self.world.bodies[i];
            b.structure.orientation[0] = q;
            b.solver.reset_history(&b.structure);
        }
        let flint_rho = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.of("flint"))
            .unwrap_or(2600.0);
        let mut flake = Piece::solid(
            "flint",
            flint_rho,
            Form::Block {
                size: DVec3::new(0.11, 0.022, 0.065),
            },
        );
        flake.edge = Some(Edge {
            angle: 0.45,
            length: 0.09,
            radius: 2e-5,
        });
        let side = along.cross(up).normalize_or(DVec3::X);
        self.lay(
            Item::Piece(flake, Vec::new()),
            self.ground_under(at - side * 0.45) + up * 0.03,
            DQuat::from_rotation_arc(DVec3::Z, up),
        );
    }
}
