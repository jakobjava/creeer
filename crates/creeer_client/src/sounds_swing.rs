//! A held thing's swing derived from what the server told of it (W3-4): its
//! parts' places, turns, sizes and masses, swung by the same assembly law the
//! server times by. Split from `sounds_things.rs` for the line limit.

/// A held thing's swing, its head's mass (kg) and head size (m, its volume's
/// cube root), derived from what the server told of it: its parts' places,
/// turns, sizes and masses about their centre, and where the hand holds it
/// (`ItemLook::grip`). The same assembly maths the server swings by, on block
/// forms at each part's own density (mass over its box volume): exact masses
/// and geometry as told, within the box-for-rod tolerance. None where the
/// thing has no grip told (not a held tool) or no parts.
pub fn swing_of_look(
    look: &creeer_net::message::ItemLook,
) -> Option<(creeer_sim::strike::Swing, f64, f64)> {
    use creeer_sim::items::{Assembly, Form, Part, Piece};
    let grip = look.grip?;
    let mut parts = Vec::new();
    for p in &look.parts {
        let size = p.half * 2.0;
        let volume = size.x * size.y * size.z;
        if volume.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || p.mass <= 0.0 {
            continue;
        }
        parts.push(Part {
            piece: Piece::solid("part", p.mass / volume, Form::Block { size }),
            at: p.at - grip,
            turn: p.turn,
        });
    }
    if parts.is_empty() {
        return None;
    }
    let assembly = Assembly {
        parts,
        bindings: Vec::new(),
        hold: f64::INFINITY,
    };
    let s = assembly.swinging();
    let head = &look.parts[s.head];
    let size = head.half * 2.0;
    let head_size = creeer_math::det::cbrt(size.x * size.y * size.z);
    Some((
        creeer_sim::strike::swing_of(s.mass, s.gyration, s.carry, s.strike),
        head.mass,
        head_size,
    ))
}

/// Where in its swing a swing of `swing` is, `seconds` after it began:
/// raising until its downswing (-1 to 0), striking (0 to 1, the head's angle
/// as the square of the time: its spin builds evenly), freeing the tool
/// after the blow (1 to 2); none past its cycle. The blow at the swing's own
/// raise + downswing (the server's law, `creeer_sim`).
pub fn swing_progress(swing: &creeer_sim::strike::Swing, seconds: f64) -> Option<f64> {
    let blow = swing.to_blow();
    Some(match seconds {
        t if !(0.0..creeer_sim::strike::CYCLE).contains(&t) => return None,
        t if t < swing.raise => t / swing.raise - 1.0,
        t if t < blow => {
            let x = (t - swing.raise) / swing.strike;
            x * x
        }
        t => 1.0 + (t - blow) / (creeer_sim::strike::CYCLE - blow),
    })
}
