//! A brace built from its row (`crank: Some((throw, handle))` with an `auger`; ADR-0157): a wooden
//! crank, its handle in the middle and a pad to lean on at its back, and a steel bit in its nose: a
//! flat bar twisted, a lead screw at its tip. The bow is as thick as the row's mass leaves it.
//!
//! Its frame: the handle's middle at the origin (`grip_offset`), the handle along x, the bit ahead
//! of it (+x), the axis it all turns about `throw` away (+y).

use super::Recipe;
use crate::items::{Assembly, Form, Item, Part, Piece, WorkingEnd};
use creeer_math::glam::{DQuat, DVec3};
use std::f64::consts::{FRAC_PI_2, PI};

/// The bow's arms stand clear of the handle by this (m): it turns free in the hand.
const CLEAR: f64 = 0.012;
/// The pad's radius and thickness, and how far behind the bow it is (m).
const PAD: (f64, f64) = (0.034, 0.030);
const BEHIND: f64 = 0.055;
/// The nose that holds the bit, and the bit's plain shank before it twists (m; its radius).
const NOSE: f64 = 0.060;
const SHANK: (f64, f64) = (0.004, 0.050);
/// The lead screw before the cutting edges (m: its radius and its length).
const SCREW: (f64, f64) = (0.0025, 0.008);

pub(super) fn crank_item(
    row: &Recipe,
    haft_rho: f64,
    head_rho: f64,
    haft_mass: f64,
    (throw, handle): (f64, f64),
) -> Result<Item, String> {
    let Some((radius, pitch)) = row.auger else {
        return Err(format!("{}: a crank with nothing to turn", row.name));
    };
    if !(throw > 0.03 && handle > 0.06 && throw.is_finite() && handle.is_finite()) {
        return Err(format!(
            "{}: a crank {throw} m out with a handle {handle} m long is none a hand turns",
            row.name
        ));
    }
    let rod = |(radius, length): (f64, f64)| Form::Rod { radius, length };
    let weighs = |rho: f64, (r, l): (f64, f64)| rho * PI * r * r * l;
    let grip = (row.radius, handle);
    // What the bow weighs: two arms, and the necks before and behind them.
    let bow = haft_mass
        - weighs(haft_rho, grip)
        - weighs(haft_rho, PAD)
        - weighs(head_rho, SHANK)
        - weighs(head_rho, SCREW);
    let long = 2.0 * throw + BEHIND + NOSE;
    let thick = (bow.max(0.0) / (haft_rho * PI * long)).sqrt();
    if !(0.007..=0.02).contains(&thick) {
        return Err(format!(
            "{}: its mass leaves a bow {thick} m thick",
            row.name
        ));
    }
    let wood = |size| Piece::solid(&row.haft_material, haft_rho, rod(size));
    let steel = |form| Piece::solid(&row.head_material, head_rho, form);
    let size = DVec3::new(row.head_dims.0, row.head_dims.1, row.head_dims.2);
    let mut twist = steel(Form::Block { size });
    twist.working = Some(WorkingEnd::Auger { radius, pitch });
    let across = DQuat::from_rotation_z(FRAC_PI_2);
    let part = |piece, x: f64, y: f64, turn| Part {
        piece,
        at: DVec3::new(x, y, 0.0),
        turn,
    };
    let arm = 0.5 * handle + CLEAR;
    // Along the axis, one behind the other from the bow on.
    let nose = arm + NOSE;
    let shank = nose + SHANK.1;
    let cuts = shank + size.x;
    let on = |piece, from: f64, to: f64| part(piece, 0.5 * (from + to), throw, DQuat::IDENTITY);
    let parts = vec![
        part(wood(grip), 0.0, 0.0, DQuat::IDENTITY),
        part(wood((thick, throw)), -arm, 0.5 * throw, across),
        part(wood((thick, throw)), arm, 0.5 * throw, across),
        on(wood((thick, BEHIND)), -arm - BEHIND, -arm),
        on(wood(PAD), -arm - BEHIND - PAD.1, -arm - BEHIND),
        on(wood((thick, NOSE)), arm, nose),
        on(steel(rod(SHANK)), nose, shank),
        on(twist, shank, cuts),
        on(steel(rod(SCREW)), cuts, cuts + SCREW.1),
    ];
    Ok(Item::Made(Box::new(Assembly {
        parts,
        bindings: Vec::new(),
        hold: row.hold_n,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_data::Data;

    /// Its bit is where its numbers say, turned about an axis its handle is off by the crank.
    #[test]
    fn a_crank_is_a_bit_on_an_axis_its_handle_goes_round() {
        let data = Data::base();
        let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
        let row = (Recipe::all(&data).expect("tools").into_iter())
            .find(|t| t.crank.is_some())
            .expect("a crank");
        let (throw, _) = row.crank.expect("a crank");
        let Item::Made(made) = row.item(&densities).expect("item") else {
            panic!("made");
        };
        let bit = made.bit().expect("a bit");
        let (radius, pitch) = row.auger.expect("an auger");
        assert!((bit.radius - radius).abs() < 1e-12 && (bit.pitch - pitch).abs() < 1e-12);
        assert!((bit.throw - throw).abs() < 1e-12);
        assert!(bit.way.dot(DVec3::X) > 1.0 - 1e-12);
        // (Its handle is at the origin, along the axis.)
        assert!((bit.tip.reject_from(bit.way).length() - throw).abs() < 1e-12);
        assert!((made.mass() - row.mass).abs() < 0.02 * row.mass);
    }

    /// A bit on a haft straight behind it is not turned by one.
    #[test]
    fn a_bit_without_a_crank_is_none() {
        let data = Data::base();
        let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
        for row in Recipe::all(&data).expect("tools") {
            if let Item::Made(made) = row.item(&densities).expect("item") {
                assert_eq!(made.bit().is_some(), row.crank.is_some(), "{}", row.name);
            }
        }
    }
}
