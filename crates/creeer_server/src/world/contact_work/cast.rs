//! The casts that find where a blow, a drag's aim or a disc meets a solid, in its local frame.

use super::resolve::WorkFrame;
use super::*;

/// Half the thickness (m) of a head a centimetre behind its edge (an axe's 25°): a slit
/// narrower than twice this does not let it through.
const HALF_THICK: f64 = 0.002;

/// Where a head whose edge finds nothing before it meets the walls of a slit it is too thick
/// for: on the line of the blow, as deep as the nearer wall begins. A blow is a line, and one
/// aimed where the last had split the wood went down the 1.2 mm split and struck nothing (a
/// piece held still by the free hand is struck in the same place twice, 2026-12-23).
fn cast_slit(
    solid: &SolidBody,
    from: DVec3,
    way: DVec3,
    (far, driven): (f64, bool),
) -> Option<SolidHit> {
    if !driven {
        return None;
    }
    let u = way.any_orthonormal_vector();
    let v = way.cross(u);
    let hit = [u, -u, v, -v]
        .into_iter()
        .filter_map(|side| solid.raycast(from + side * HALF_THICK, way, far))
        .min_by(|a, b| a.distance.total_cmp(&b.distance))?;
    // (Its walls guide the edge, whatever the skin is they begin under.)
    Some(SolidHit {
        point: from + way * hit.distance,
        surface: FaceSurface::Split,
        ..hit
    })
}

/// The past cast with the outward fallback, in the solid's local
/// frame (m): in from behind the aimed point along the drive
/// (0.45 m behind, 1.5 m reach), falling back to squarely in from
/// outside at that station — radially from the grain axis (+Z local)
/// through the aimed point's own flank (0.45 m out, 1.5 m reach) —
/// then from further behind (0.8 m, 2.5 m reach). A drive running
/// obliquely along the work can graze past the remaining surface
/// (the aimed point stands where matter has since been cut away);
/// the outward cast meets it squarely. The built handler and a
/// drag's streamed aim (`resolve_aim`, ADR-00XX) use this full
/// sequence; the plain handler's past cast is its two aim casts
/// (see [`ServerWorld::resolve_aim`]).
pub(super) fn cast_past(
    solid: &SolidBody,
    at_local: DVec3,
    aim_local: DVec3,
    driven: bool,
) -> Option<SolidHit> {
    let outward = DVec3::new(at_local.x, at_local.y, 0.0).normalize_or(DVec3::Y);
    solid
        .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
        .or_else(|| cast_slit(solid, at_local - aim_local * 0.45, aim_local, (1.5, driven)))
        .or_else(|| solid.raycast(at_local + outward * 0.45, -outward, 1.5))
        .or_else(|| solid.raycast(at_local - aim_local * 0.8, aim_local, 2.5))
}

/// The cast of `ray` onto `solid` in `frame`, with the drive in local
/// components: the past cast — [`cast_past`] with its outward
/// fallback when `outward` (a drag aim), else its two aim casts (the
/// handler) — or along the feed through the disc centre, gated to
/// hits inside the disc radius (m) of the centre.
pub(super) fn cast_hit(
    solid: &SolidBody,
    frame: &WorkFrame,
    at: DVec3,
    way: DVec3,
    ray: &WorkRay,
    outward: bool,
) -> Option<(SolidHit, DVec3)> {
    match ray {
        WorkRay::Past | WorkRay::Driven | WorkRay::Drawn(_) => {
            let driven = *ray == WorkRay::Driven;
            let aim_local = frame.local_dir(way).normalize_or(DVec3::NEG_Z);
            let at_local = frame.local_point(at);
            let hit = if outward {
                cast_past(solid, at_local, aim_local, driven)?
            } else {
                solid
                    .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
                    .or_else(|| {
                        cast_slit(solid, at_local - aim_local * 0.45, aim_local, (1.5, driven))
                    })
                    .or_else(|| solid.raycast(at_local - aim_local * 0.8, aim_local, 2.5))?
            };
            Some((hit, aim_local))
        }
        WorkRay::Disc { centre, radius, .. } => {
            let centre_l = frame.local_point(*centre);
            let into_l = frame.local_dir(way).normalize_or_zero();
            if into_l == DVec3::ZERO {
                return None;
            }
            let diag = solid
                .bounds()
                .map_or(*radius, |(lo, hi)| (hi - lo).length());
            let reach = radius + diag;
            // The feed line meets the workpiece outside the disc, before
            // and past its centre: the rim never reaches it this pass.
            let reached = |hit: &SolidHit| (hit.point - centre_l).length() <= radius + 1e-9;
            let hit = (solid.raycast(centre_l - into_l * reach, into_l, 2.0 * reach))
                .filter(reached)
                .or_else(|| solid.raycast(centre_l, into_l, 2.0 * reach))
                .filter(reached)?;
            Some((hit, into_l))
        }
    }
}
