//! Chips between cuts (the user's play, 2026-12-11: blows a few centimetres apart left thin
//! slices of wood standing between their grooves). An axe's wedge drives the wood beside its
//! groove along the grain; where another cut lies within reach along the grain, the strip
//! between the two splits off along the grain at the shallower groove's floor and comes out as
//! a chip — how a real notch comes clean (a chopper's top and bottom cuts pop the chip between
//! them). It goes only if the blow's fracture share pays for the split: the split's area (its
//! length along the grain times the cut's width) times the wood's mode-I fracture energy
//! along the grain (`MatterLaw::g_split`), the same law riving uses.

use super::calibration::FRACTURE_SHARE;
use crate::solid::{FaceSurface, PlaneExtent, SolidBody, SolidCut};
use creeer_materials::MatterLaw;
use creeer_math::glam::DVec3;

/// How far along the grain from a groove its push is felt (m): a chip is at most this long.
const REACH: f64 = 0.25;
/// Probe spacing along the grain (m).
const STEP: f64 = 0.005;
/// A rise in the surface this deep (m) is another cut, not the stem's taper or bow.
const RISE: f64 = 0.005;
/// How far outside the groove's mouth the chip's box reaches (m): past any surface there.
const OUT: f64 = 0.15;

/// After a wedge groove `cut` carved `solid` with a blow of `energy` J: splits off the wood
/// standing between it and any cut within [`REACH`] along the grain, each side, as the blow's
/// fracture share pays (`law.g_split` × split area against the budget below). Keyed only on
/// the groove's geometry and that budget (GS-2): any caller applying a wedge groove gets
/// the same release. The cuts applied (each a box of the chip) and the volume removed (m³).
pub(super) fn release(
    solid: &mut SolidBody,
    law: &MatterLaw,
    cut: &SolidCut,
    energy: f64,
) -> (Vec<SolidCut>, f64) {
    let (mut cuts, mut removed) = (Vec::new(), 0.0);
    let SolidCut::Wedge {
        point,
        into,
        edge,
        half_width,
        ..
    } = *cut
    else {
        return (cuts, removed);
    };
    let Some(grain) = solid.grain.map(DVec3::normalize_or_zero) else {
        return (cuts, removed);
    };
    // The blow's way and its edge, square to the grain (the split runs along it).
    let into = (into - grain * into.dot(grain)).normalize_or_zero();
    let edge = (edge - grain * edge.dot(grain)).normalize_or_zero();
    if into == DVec3::ZERO || edge == DVec3::ZERO {
        return (cuts, removed);
    }
    let Some((floor0, _)) = probe(solid, point, into, 0.0, grain) else {
        return (cuts, removed);
    };
    let mut budget = FRACTURE_SHARE * energy;
    for side in [1.0, -1.0] {
        let Some((at, floor)) = ridge(solid, point, into, grain, side, floor0) else {
            continue;
        };
        let length = at.abs();
        let need = law.g_split * length * 2.0 * half_width;
        if need > budget {
            continue;
        }
        let centre = point + grain * (0.5 * at) + into * (0.5 * (floor - OUT));
        let chip = SolidCut::Plane {
            point: centre,
            normal: grain,
            kerf: length,
            extent: Some(PlaneExtent {
                center: centre,
                along: into,
                half_along: 0.5 * (floor + OUT),
                across: edge,
                half_across: half_width,
            }),
            // The chip's floor is wood split along the grain.
            surface: FaceSurface::Split,
        };
        let res = solid.apply(chip.clone());
        if res.removed_volume > 0.0 {
            budget -= need;
            removed += res.removed_volume;
            cuts.push(chip);
        }
    }
    (cuts, removed)
}

/// How deep (m, along `into` from `point`, the groove's mouth) the surface lies `s` m along the
/// grain from it, and what that surface is; none past the solid's end.
fn probe(
    solid: &SolidBody,
    point: DVec3,
    into: DVec3,
    s: f64,
    grain: DVec3,
) -> Option<(f64, FaceSurface)> {
    let origin = point + grain * s - into * OUT;
    let hit = solid.raycast(origin, into, OUT + 1.0)?;
    Some(((hit.point - point).dot(into), hit.surface))
}

/// The ridge on `side` of the groove whose floor lies `floor0` deep: where along the grain the
/// next cut's floor is (m) and the split's depth (the shallower floor), if wood stands proud of
/// it between them. A rise is another cut only where its surface is cut wood, never bark.
fn ridge(
    solid: &SolidBody,
    point: DVec3,
    into: DVec3,
    grain: DVec3,
    side: f64,
    floor0: f64,
) -> Option<(f64, f64)> {
    let mut crest = floor0;
    let mut valley: Option<(f64, f64)> = None;
    let mut k = 1.0;
    while k * STEP <= REACH {
        let s = side * k * STEP;
        let Some((t, surface)) = probe(solid, point, into, s, grain) else {
            break;
        };
        match valley {
            None if t < crest => crest = t,
            None if t > crest + RISE && surface != FaceSurface::Bark => valley = Some((s, t)),
            Some((_, deepest)) if t >= deepest => valley = Some((s, t)),
            Some((_, deepest)) if t < deepest - RISE => break,
            _ => {}
        }
        k += 1.0;
    }
    let (at, deepest) = valley?;
    let floor = floor0.min(deepest);
    (floor > crest + RISE).then_some((at, floor))
}
