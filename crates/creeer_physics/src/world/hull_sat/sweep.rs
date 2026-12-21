//! Reject a pair only if a rotating separating plane still separates its
//! swept polygons. Both 5 mm skins and twice the step travel are retained.
use super::{DVec3, Hull, Placed, Pose, RawContact, contacts};
use crate::world::hull::Surface;

pub(in crate::world) fn with_sweep(
    (pose_a, a): (Pose, &Hull),
    (pose_b, b): (Pose, &Hull),
    margin: f64,
    sweep: Option<&Sweep>,
) -> Vec<RawContact> {
    crate::world::scratch::with(|s| with_sweep_inner((pose_a, a), (pose_b, b), margin, sweep, s))
}

pub(in crate::world) fn with_sweep_inner(
    (pose_a, a): (Pose, &Hull),
    (pose_b, b): (Pose, &Hull),
    margin: f64,
    sweep: Option<&Sweep>,
    s: &mut crate::world::scratch::Scratch,
) -> Vec<RawContact> {
    let margin = sweep.map_or(margin, |sv| {
        margin.min(sv.reach(
            pose_b.position - pose_a.position,
            a.bounding_radius(),
            b.bounding_radius(),
        ))
    });
    if a.detail.is_none() && b.detail.is_none() {
        return contacts(
            &Placed::new(a, pose_a),
            &Placed::new(b, pose_b),
            margin,
            sweep,
            s,
        );
    }
    let mut out = Vec::new();
    let right: Vec<_> = b.surfaces().map(|sv| (sv, sv.bounds(pose_b))).collect();
    for left in a.surfaces() {
        let (lo, hi) = left.bounds(pose_a);
        for &(sv, (min, max)) in &right {
            if (lo - max).max(min - hi).max_element() <= margin {
                let raw = contacts(
                    &Placed::place(left, pose_a),
                    &Placed::place(sv, pose_b),
                    margin,
                    sweep,
                    s,
                );
                out.extend(raw);
            }
        }
    }
    out
}

pub(in crate::world) struct Sweep {
    pub dt: f64,
    pub relative_velocity: DVec3,
    pub spin: [DVec3; 2],
    pub skin: f64,
}

impl Sweep {
    fn reach(&self, dx: DVec3, ra: f64, rb: f64) -> f64 {
        let [wa, wb] = self.spin;
        let dv = self.relative_velocity;
        let relative = |omega: DVec3, radius: f64| {
            // Integrate in either rotating frame over 2 dt. The centre
            // separation grows by dv*t. Any other point adds at most
            // |wa-wb|*radius to the relative speed.
            (dv - omega.cross(dx)).length()
                + self.dt * omega.cross(dv).length()
                + (wa - wb).length() * radius
        };
        self.skin + 2.0 * self.dt * relative(wa, rb).min(relative(wb, ra))
    }

    pub(super) fn apart(&self, a: &Placed<'_>, b: &Placed<'_>, n: DVec3, gap: f64) -> bool {
        if gap <= self.skin {
            return false;
        }
        let t = 2.0 * self.dt;
        let [wa, wb] = self.spin;
        let dx = b.pose.position - a.pose.position;
        // In the frame of the reference body, a vertex on the other
        // moves at dv - w x dx + (other_w - w) x r. Bound the second
        // derivative over the whole sweep. The resulting lower bound
        // on distance is concave, so its minimum is at an endpoint.
        let separated = |p: &Placed<'_>, w: DVec3, other_w: DVec3, sign: f64| {
            let dw = other_w - w;
            let dv = self.relative_velocity;
            let v = dv - w.cross(dx);
            let acc = w.cross(dv).length();
            let common = w.length() * (v.length() + t * acc) + acc;
            let radial = (w.length() + other_w.length()) * dw.length();
            let axis = n * sign;
            let slope = axis.cross(dw) * t;
            let mut initial = f64::INFINITY;
            let mut end = f64::INFINITY;
            for &point in &p.vertices {
                let arm = point - p.pose.position;
                let start = axis.dot(arm);
                initial = initial.min(start);
                end = end.min(start + slope.dot(arm) - 0.5 * t * t * radial * arm.length());
            }
            gap + n.dot(v) * t + (end - initial) - 0.5 * t * t * common > self.skin
        };
        separated(b, wa, wb, 1.0) || separated(a, wb, wa, -1.0)
    }
}

#[test]
fn closing_and_rotating_faces_survive_the_sweep_in_either_order() {
    use creeer_math::glam::DQuat;
    let block = Hull::cuboid(DVec3::splat(0.5));
    let pose = |x| Pose {
        position: DVec3::X * x,
        rotation: DQuat::IDENTITY,
    };
    for sign in [-1.0, 1.0] {
        let meets = |distance, velocity, spin| {
            let sweep = Sweep {
                dt: 1.0 / 60.0,
                relative_velocity: DVec3::X * velocity * sign,
                spin: [DVec3::ZERO, DVec3::Z * spin],
                skin: 0.010,
            };
            !with_sweep(
                (pose(0.0), &block),
                (pose(sign * distance), &block),
                0.2,
                Some(&sweep),
            )
            .is_empty()
        };
        assert!(meets(1.009, 0.0, 0.0));
        assert!(!meets(1.025, 0.0, 0.0));
        assert!(meets(1.025, -1.0, 0.0));
        assert!(!meets(1.025, 1.0, 0.0));
        assert!(meets(1.025, 0.0, 2.0));
    }
}

/// Cached-surface twin of [`with_sweep`]: the placed surfaces and their bounds are built
/// once per detect item and reused for every pair, instead of per pair per surface
/// (equivalent computation, no reallocating; values identical to [`with_sweep`]).
pub(in crate::world) fn with_sweep_cached<'a>(
    a: &[SurfCache<'a>],
    b: &[SurfCache<'a>],
    ra: f64,
    rb: f64,
    margin: f64,
    sweep: Option<&Sweep>,
) -> Vec<RawContact> {
    crate::world::scratch::with(|s| with_sweep_cached_inner(a, b, ra, rb, margin, sweep, s))
}

pub(in crate::world) fn with_sweep_cached_inner<'a>(
    a: &[SurfCache<'a>],
    b: &[SurfCache<'a>],
    ra: f64,
    rb: f64,
    margin: f64,
    sweep: Option<&Sweep>,
    s: &mut crate::world::scratch::Scratch,
) -> Vec<RawContact> {
    let margin = sweep.map_or(margin, |sv| {
        margin.min(sv.reach(
            b[0].placed.pose.position - a[0].placed.pose.position,
            ra,
            rb,
        ))
    });
    let single_outer = |c: &[SurfCache<'a>]| c.len() == 1 && matches!(c[0].surf, Surface::Outer(_));
    if single_outer(a) && single_outer(b) {
        return contacts(&a[0].placed, &b[0].placed, margin, sweep, s);
    }
    let mut out = Vec::new();
    let right: Vec<&SurfCache<'a>> = b.iter().collect();
    for left in a {
        for sv in &right {
            if (left.bounds.0 - sv.bounds.1)
                .max(sv.bounds.0 - left.bounds.1)
                .max_element()
                <= margin
            {
                let raw = contacts(&left.placed, &sv.placed, margin, sweep, s);
                out.extend(raw);
            }
        }
    }
    out
}

/// One detect item's placed surface: the surface itself, its world Placed twin and bounds.
pub(in crate::world) struct SurfCache<'a> {
    pub surf: Surface<'a>,
    pub placed: Placed<'a>,
    pub bounds: (DVec3, DVec3),
}

/// Every hull item's placed surfaces for items flagged in `need`, built once per
/// detect call and reused by every pair that item takes part in (see [`with_sweep_cached`]).
pub(in crate::world) fn surf_caches_masked<'a>(
    items: &'a [crate::world::detect::Item],
    need: &[bool],
) -> Vec<Option<Vec<SurfCache<'a>>>> {
    items
        .iter()
        .zip(need)
        .map(|(it, &want)| {
            if !want {
                return None;
            }
            match &it.shape {
                crate::world::shape::Shape::Hull(h) => Some(
                    h.surfaces()
                        .map(|s| SurfCache {
                            surf: s,
                            placed: Placed::place(s, it.pose),
                            bounds: s.bounds(it.pose),
                        })
                        .collect(),
                ),
                _ => None,
            }
        })
        .collect()
}
