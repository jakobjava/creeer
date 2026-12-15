use super::*;
use crate::message::{from_bytes, to_bytes};

#[test]
fn mech_commands_and_state_round_trip() {
    let cmds = [
        MechCommand::MountAxle {
            host: Some(EntityId(7)),
            at: DVec3::new(1.0, 2.0, 3.0),
            axis: DVec3::X,
            radius: 0.05,
            length: 0.8,
        },
        MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Gear {
                radius: 0.16,
                teeth: 16,
            },
            along: 0.2,
        },
        MechCommand::Crank { crank: 3, dir: -1 },
        MechCommand::SetWind(DVec3::new(6.0, 0.0, 0.0)),
        MechCommand::Attach {
            axle: 1,
            spec: MechSpec::CrankPin { offset: 0.22 },
            along: 0.2,
        },
        MechCommand::MountSlider {
            host: Some(EntityId(9)),
            at: DVec3::new(0.0, 1.2, 0.2),
            axis: DVec3::Y,
            mass: 45.0,
            pitman_len: 1.2,
        },
        MechCommand::MountMeasuredGear {
            axle: 2,
            solid: EntityId(17),
            along: -0.15,
        },
    ];
    for c in cmds {
        let back: MechCommand = from_bytes(&to_bytes(&c)).expect("decode");
        assert_eq!(back, c);
    }
    let state = MechNetState {
        parts: vec![MechPartView {
            id: 1,
            spec: MechSpec::Winch {
                radius: 0.12,
                max_rope: 8.0,
            },
            axle: Some(1),
            pos: DVec3::Y,
            axis: DVec3::Z,
            angle: 1.25,
            speed: 3.5,
            torque: -22.0,
            brake: true,
            rope_out: 2.1,
            hooked: Some(EntityId(15)),
            tension: 245.0,
            cam_lift: 0.0,
            measured_solid: Some(EntityId(17)),
        }],
        belts: vec![MechBeltView {
            id: 1,
            a: 2,
            b: 3,
            a_pos: DVec3::ZERO,
            b_pos: DVec3::X,
            a_radius: 0.2,
            b_radius: 0.15,
            axis: DVec3::Z,
            slipping: true,
        }],
        wind: DVec3::new(6.0, 0.0, 0.0),
        pitmans: vec![MechPitmanView { pin: 4, slider: 5 }],
    };
    let back: MechNetState = from_bytes(&to_bytes(&state)).expect("decode");
    assert_eq!(back, state);
}
