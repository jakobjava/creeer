//! The `MECH` section's per-element state codes: the grip and flow byte
//! codes each drivetrain element's saved state trails (`mech.rs`'s
//! `mech_bytes`/`mech_from`).

use creeer_mech::{Flow, Grip};

pub(super) fn grip_code(g: Grip) -> u8 {
    match g {
        Grip::Stuck => 0,
        Grip::Slipping(1) => 1,
        Grip::Slipping(_) => 2,
        Grip::Meshed(1) => 3,
        Grip::Meshed(_) => 4,
        Grip::Free => 5,
    }
}

pub(super) fn grip_from(code: u8) -> Grip {
    match code {
        1 => Grip::Slipping(1),
        2 => Grip::Slipping(-1),
        3 => Grip::Meshed(1),
        4 => Grip::Meshed(-1),
        5 => Grip::Free,
        _ => Grip::Stuck,
    }
}

pub(super) fn flow_code(f: Flow) -> u8 {
    match f {
        Flow::Forward => 0,
        Flow::Backward => 1,
        Flow::Neutral => 2,
    }
}

pub(super) fn flow_from(code: u8) -> Flow {
    match code {
        1 => Flow::Backward,
        2 => Flow::Neutral,
        _ => Flow::Forward,
    }
}
