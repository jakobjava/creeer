//! How a shaving (`shaving_fx.rs`) is wound.

use creeer_math::det;
use creeer_math::glam::DVec3;
use creeer_render::{Grain, MeshData, MeshVertex};

/// How tightly one winds: its inmost turn's radius, and what a metre of thickness adds (m, 1);
/// how far apart its turns lie, in thicknesses, and at least (m).
const INMOST: f64 = 3.6e-3;
const STIFF: f64 = 8.0;
const APART: (f64, f64) = (2.5, 1.1e-3);
/// A shaving is as much shorter than the wood it came from as it is squeezed together.
pub(super) const SHORTER: f64 = 0.85;
/// How far it runs to one side as it winds (m a radian): no edge is held quite square.
const RUNS: f64 = 7e-4;
/// Its turn is drawn in steps of this (rad: fifteen degrees).
const STEP: f64 = 0.262;
/// Where on its round the newest of it is (rad from the way the edge goes, over the wood): there
/// it leaves the edge up the blade's upper side, a square angle from here.
pub(super) const NEWEST: f64 = 4.15;

/// A shaving's size: how long the way it came from is, how wide and how thick it is (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Size {
    pub long: f64,
    pub wide: f64,
    pub thick: f64,
}

/// How far it is wound round (rad), and its outmost radius (m).
pub(super) fn wound(size: Size) -> (f64, f64) {
    let inmost = INMOST + STIFF * size.thick;
    let grows = (APART.0 * size.thick).max(APART.1) / std::f64::consts::TAU;
    // long = inmost*a + grows*a*a/2
    let long = size.long * SHORTER;
    let a = ((inmost * inmost + 2.0 * grows * long).sqrt() - inmost) / grows;
    (a, inmost + grows * a)
}

/// A shaving wound up, about its middle, its axis y: its x the way the edge went, its z off the
/// wood.
pub(super) fn curl(size: Size, token: Option<u16>) -> MeshData {
    let mut mesh = MeshData::default();
    let (turns, outmost) = wound(size);
    let grows = (APART.0 * size.thick).max(APART.1) / std::f64::consts::TAU;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // some hundred steps
    let steps = ((turns / STEP).ceil() as u32).clamp(2, 400);
    // Two skins, a thickness apart, each seen from its side; and the edges between them.
    let row = |k: u32| -> [DVec3; 4] {
        let back = turns * f64::from(k) / f64::from(steps);
        let r = outmost - grows * back;
        // (It runs a little to one side, and its edges are not cut with a rule.)
        let (s, c) = det::sin_cos(NEWEST - back);
        let aside = 0.02 * size.wide * det::sin(1.3 * back + 0.7) + RUNS * back;
        // (The first of it was narrower: the edge came into the wood.)
        let starts = 1.0 - 0.3 * (back / turns) * (back / turns);
        let torn =
            |by: f64| 0.5 * size.wide * starts * (1.0 - 0.04 * (1.0 + det::sin(by * back + by)));
        let at = |r: f64, y: f64| DVec3::new(r * c, y, r * s);
        let (lo, hi) = (aside - torn(4.1), aside + torn(5.3));
        let thin = (r - size.thick).max(0.2 * r);
        [at(r, lo), at(r, hi), at(thin, lo), at(thin, hi)]
    };
    let mut quad = |ring: [DVec3; 4], faces: DVec3| {
        let base = u32::try_from(mesh.vertices.len()).unwrap_or(0);
        let [a, b, c, d] = ring;
        let n = (b - a).cross(d - a).normalize_or(DVec3::Y);
        let (n, ring) = if n.dot(faces) < 0.0 {
            (-n, [d, c, b, a])
        } else {
            (n, ring)
        };
        let n = n.as_vec3();
        for p in ring {
            let v = MeshVertex::plain(p.as_vec3().to_array(), n.to_array());
            mesh.vertices.push(match token {
                Some(token) => v.as_part(token, Grain::Round, None),
                None => v,
            });
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };
    for k in 0..steps {
        let ([a, b, c, d], [e, f, g, h]) = (row(k), row(k + 1));
        let out = DVec3::new(a.x, 0.0, a.z);
        quad([a, b, f, e], out);
        quad([c, d, h, g], -out);
        quad([a, e, g, c], -DVec3::Y);
        quad([b, f, h, d], DVec3::Y);
    }
    mesh
}
