//! The shoulders' skin (ADR-0128): the arm's turn about itself builds up along the upper arm, as
//! the muscles and the sleeve about it wind, and none of it is at the shoulder. The model has one
//! bone an upper arm; all its turn at the shoulder wound the jacket over the shoulder blade
//! into a hump (the user, 2026-12-23: "the upper body looks completely deformed"). So each arm is
//! given a second bone that goes with it but does not turn (a "twist bone", as rigs for film
//! and games have it), and its skin passes from that one to its own from shoulder to elbow.

use crate::animate::Upper;
use creeer_art::model::Model;
use creeer_art::model_skin::Bone;

/// The upper arms' names in the model (right, left).
const ARMS: [&str; 2] = ["upper_arm.R", "upper_arm.L"];

/// Adds the two shoulders' bones to `model` (right, left, after its own) and shares the upper
/// arms' skin out between them and the arms' own.
///
/// # Errors
/// If the model has no upper arms, or too many bones to add to.
pub(crate) fn wind_along_the_arms(model: &mut Model) -> Result<(), String> {
    for (side, name) in ARMS.into_iter().enumerate() {
        let arm = (model.bones.iter().position(|b| b.name == name))
            .ok_or_else(|| format!("the engineer has no {name}"))?;
        let [arm, root] =
            [arm, model.bones.len()].map(|b| u8::try_from(b).map_err(|e| e.to_string()));
        let (arm, root) = (arm?, root?);
        let head = model.bones[usize::from(arm)].head;
        model.bones.push(Bone {
            name: format!("shoulder{}", &name[name.len() - 2..]),
            head,
        });
        let upper = Upper::of(side);
        for v in &mut model.vertices {
            let Some(k) = (0..4).find(|&k| v.bones[k] == arm && v.weights[k] > 0.0) else {
                continue;
            };
            #[allow(clippy::cast_possible_truncation)] // a share of a weight
            let own = upper.along(v.position.map(f64::from).into()) as f32;
            // (A fifth bone's place is its least one's, whose share, a hundredth or so, goes to
            // the arm; not the arm's own, nor any that carries it.)
            let Some(free) = (0..4)
                .filter(|&j| j != k && v.weights[j] < 0.05)
                .min_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]))
            else {
                continue;
            };
            let whole = v.weights[k] + v.weights[free];
            v.weights[k] = whole * own;
            v.bones[free] = root;
            v.weights[free] = whole * (1.0 - own);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "people_skin_tests.rs"]
mod tests;
