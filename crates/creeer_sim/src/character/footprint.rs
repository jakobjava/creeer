//! The ground under the feet (G2.11, ADR-0042): found where a person's feet are, not at one
//! point under the hips.
//!
//! The legs are one strut from the hips to the ground a ray finds below them (ADR-0023). One
//! point fell through what a foot spans: *bridge_demo*'s deck has 100 mm between its 150 mm
//! boards, and a person stopping with the hips over a gap between its stringers fell 0.37 m
//! until the body struck the deck and broke it; over a stringer the ray found the stringer's
//! top 5 cm down, and a person walking over the deck bobbed at every board. And it climbed what
//! feet step over or stand astride: a log, a sleeper, a sill or a stringer lying on the ground
//! lifted the body as it passed under the hips.
//!
//! So where the one ray may be wrong (it finds nothing, a body, or the ground beyond the legs'
//! length, or a body lies within a step of the hips' line: through a deck lying on the ground
//! it finds the ground between two boards, and the legs dropped to it at every gap), four more
//! look under the feet: half a boot's length ahead and behind (along the way walked, else as the
//! body faces), and each foot's line either side. Along either line:
//! - **A gap the feet span:** the ground under the hips lower than on both sides by more than
//!   [`SPANNED`] (or nothing under it): the legs stand on the sides, the lower of the two, as a
//!   foot across a gap rests on its edges, and press where that side's ray met it (taken under
//!   the hips, in the gap, they pushed a loose board beyond its edge and tipped it).
//! - **A narrow thing the feet step over or stand astride:** the thing under the hips falls away
//!   on a side, and a step out on both sides (twice as far: two more rays, in this case alone)
//!   lies the fixed ground, lower by at most [`STEPPED_OVER`] plus the legs' own standing
//!   compression (the excess above [`STEPPED_OVER`] up to it is lifted over the thing, ADR-0042
//!   decision 2 addendum): the legs stand on that ground as
//!   it lies under the hips (the two's mean, so a slope is not climbed), as people step over
//!   what lies across their way, their centre rising only a few centimetres (Chou et al. 2001),
//!   and stand astride a beam lying along it. Anything narrower than a step is so: a log up to
//!   0.3 m and as far past it as the legs' standing compression, a sleeper, a stringer. A plank over a gap, a crate and a deck are stood on: beside
//!   them lies no fixed ground within the step (a deck board between two gaps falls away to
//!   the stringer under them, and a step out lies its next board; stepping down onto either, a
//!   person bobbed at every board and stepped over the deck's first board onto its bank).
//!
//! A gap spanned goes before a thing stepped over; elsewhere the one ray stands, bit for bit.
//!
//! The four lie inside the body's own outline (its box reaches 0.16 m ahead and 0.24 m to the
//! sides): nothing the body pushes against lies under them. The two a step out ahead and behind
//! reach beyond it, but are cast only standing on a narrow body over the ground, never walking
//! on the ground into crates. (Five rays a stride long along the way, cast at every step,
//! moved the prediction's gate against crates over a slow link: ADR-0042, Measured and
//! rejected.)

use super::{LEG_LENGTH, LEG_REACH};
use creeer_math::glam::DVec3;
use creeer_physics::world::World;
use creeer_physics::world::ray::Hit;

/// Half a work boot's length (m): a foot is 0.152 of the stature (Winter, *Biomechanics and
/// Motor Control of Human Movement*, 2009, table 4.1), 0.27 m of 1.75 m, a boot about 0.30 m.
const FOOT: f64 = 0.15;
/// Each foot's line from the body's middle (m): the feet about 0.2 m apart standing, hip width.
const STANCE: f64 = 0.1;
/// How much higher or lower than under the hips both sides must be before the feet span or
/// step over (m): less is the ground's own unevenness, met as before.
const SPANNED: f64 = 0.01;
/// The highest thing the feet step over without the body climbing it (m): people step over
/// obstacles up to about 15 % of their stature, 26 cm, their centre rising only a few
/// centimetres more than walking (Chou et al., *Gait & Posture* 13, 2001).
const STEPPED_OVER: f64 = 0.3;

/// The ground the legs of character `index` stand on, its hips at `hip`, upright along `up`,
/// going or facing `ahead` (a horizontal unit vector).
pub(super) fn ground(
    world: &World,
    index: usize,
    (hip, up): (DVec3, DVec3),
    ahead: DVec3,
) -> (Option<Hit>, f64) {
    // Support rays skip shapes containing the hip (a pile she stands in): their
    // nearest face is not the ground under her feet (physics-core #9, W3-7 piles).
    let ray = |at: DVec3| world.support_ray(at, -up, LEG_REACH, Some(index));
    let centre = ray(hip);
    let plain = |h: Hit| h.body.is_none() && h.distance <= LEG_LENGTH;
    if centre.is_some_and(plain) && !near(world, index, (hip, up)) {
        return (centre, 0.0);
    }
    let under = |h: Option<Hit>| h.filter(|h| h.normal.dot(up) > 0.0);
    let c = under(centre).map_or(f64::INFINITY, |h| h.distance);
    let ways = [ahead * FOOT, up.cross(ahead) * STANCE];
    let lines = ways.map(|d| (under(ray(hip + d)), under(ray(hip - d))));
    let spanned = (lines.iter())
        .filter_map(|&(a, b)| {
            let (a, b) = (a?, b?);
            let lower = if b.distance > a.distance { b } else { a };
            (lower.distance < c - SPANNED).then_some(lower)
        })
        .min_by(|a, b| a.distance.total_cmp(&b.distance));
    let falls_away = |h: Option<Hit>| h.is_none_or(|h| h.distance > c + SPANNED);
    let astride = |(d, (a, b)): (DVec3, (Option<Hit>, Option<Hit>))| {
        if !(c.is_finite() && (falls_away(a) || falls_away(b))) {
            return None;
        }
        let (p, q) = (under(ray(hip + 2.0 * d))?, under(ray(hip - 2.0 * d))?);
        let distance = 0.5 * (p.distance + q.distance);
        let below = distance - c;
        let fixed = p.body.is_none() && q.body.is_none();
        // A narrow thing surrounded by ground is stepped over even past [`STEPPED_OVER`],
        // up to the legs' own standing compression beyond it: the body lifts that excess
        // over it instead of climbing onto it (ADR-0042, decision 2 addendum).
        let excess = (below - STEPPED_OVER).clamp(0.0, super::legs::standing());
        let over = fixed && below > SPANNED && below <= STEPPED_OVER + super::legs::standing();
        over.then(|| {
            (
                Hit {
                    distance,
                    point: hip - up * distance,
                    normal: (p.normal + q.normal).normalize(),
                    body: None,
                },
                excess,
            )
        })
    };
    let stepped_over = || {
        (ways.into_iter().zip(lines))
            .filter_map(astride)
            .min_by(|(a, _), (b, _)| a.distance.total_cmp(&b.distance))
    };
    spanned
        .map(|h| (h, 0.0))
        .or_else(stepped_over)
        .or_else(|| centre.map(|h| (h, 0.0)))
        .map_or((None, 0.0), |(h, l)| (Some(h), l))
}

/// Whether a body other than character `index` may lie under its feet: within a step of the
/// line down from its hips at `hip` (upright along `up`), down to the legs' reach, by its
/// shapes' bounding spheres (as a ray culls them, without the ground's march).
fn near(world: &World, index: usize, (hip, up): (DVec3, DVec3)) -> bool {
    (world.bodies.iter().enumerate())
        .filter(|&(b, _)| b != index)
        .any(|(_, body)| {
            (body.shapes.iter()).any(|(node, shape)| {
                let d = body.structure.position[*node] - hip;
                let (down, r) = (-d.dot(up), shape.bounding_radius());
                let aside = (d + up * down).length();
                down > -r && down < LEG_REACH + r && aside < 2.0 * FOOT + r
            })
        })
}
