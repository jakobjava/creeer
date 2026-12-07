//! Realistic, GPU-instanced tree drawing (G1.7, G3.1 Phase 3, ADR-0031, ADR-0041):
//! data-driven flared trunks with buttress roots and subtle natural curvature, visible 3D
//! directional felling notches, progressive debarked sapwood logs, and canopy draw delegation.

use crate::part_view::{Form, Made, Thing};
use crate::physics_sandbox::PhysicsSnapshot;
pub(crate) use crate::tree_canopy::{branches, crown};
use creeer_math::glam::{DQuat, DVec3};
use creeer_math::{Frame64, det};
use creeer_render::{Instance, Material, Scene};
use creeer_sim::trees::species::TreeForm;
use creeer_sim::trees::{Species, Tree};
use std::f64::consts::TAU;

/// A mass of foliage's shape (`creeer_render::foliage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mass {
    /// A lumpy clump (a broadleaf's, a pine's).
    Clump,
    /// A conifer's whorl drooping to its tips.
    Tier,
    /// A conifer's whole crown of tiers, far off.
    Spire,
}

/// A mass of foliage to draw: its centre, its turn (its Y up the stem), its half extents, its
/// shape and its species.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foliage {
    pub centre: DVec3,
    pub turn: DQuat,
    pub half: DVec3,
    pub mass: Mass,
    pub species: u16,
}

/// How a tree is placed: tree frame to world, the tree's turn (its frame's +z up the stem), its
/// species' index and a key that makes its parts their own.
#[derive(Clone, Copy)]
pub(crate) struct Placing<F: Fn(DVec3) -> DVec3> {
    pub place: F,
    pub turn: DQuat,
    pub species: u16,
    pub key: u64,
}

/// Turns a mesh's +Y onto the tree frame's +z.
pub(crate) fn up_the_stem(turn: DQuat) -> DQuat {
    turn * DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2)
}

/// Deterministic small pseudo-random value in `[-1, 1]` from a seed.
pub(crate) fn hash_signed(seed: u64) -> f64 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    #[allow(clippy::cast_precision_loss)]
    let u = (x & 0xFFFF) as f64 / 65535.0;
    u * 2.0 - 1.0
}

/// Subtle organic trunk bow `(dx, dy)` driven by `species.form.trunk_curve`.
pub(crate) fn stem_bow(key: u64, z: f64, height: f64, curve: f64) -> DVec3 {
    if height < 2.0 || z <= 0.1 || curve <= 0.0 {
        return DVec3::ZERO;
    }
    let u = (z / height).clamp(0.0, 1.0);
    let bow = det::sin(u * std::f64::consts::PI) * (curve * height).min(0.32);
    let a = hash_signed(key ^ 0x42) * std::f64::consts::PI;
    let (s, c) = det::sin_cos(a);
    DVec3::new(c * bow, s * bow, 0.0)
}

/// A tapering wooden rod (barked log or peeled sapwood) from `a` to `b` in tree frame.
pub(crate) fn rod<F: Fn(DVec3) -> DVec3>(
    out: &mut Vec<Thing>,
    at: &Placing<F>,
    (a, b): (DVec3, DVec3),
    (ra, rb): (f64, f64),
    made: Made,
    key: u64,
) {
    let (wa, wb) = ((at.place)(a), (at.place)(b));
    let along = wb - wa;
    let length = along.length();
    if length < 1e-6 || ra <= 0.0 {
        return;
    }
    out.push(Thing {
        centre: 0.5 * (wa + wb),
        turn: DQuat::from_rotation_arc(DVec3::X, along / length),
        form: Form::Rod {
            radius: ra,
            length,
            taper: (rb / ra).clamp(0.0, 1.0),
        },
        made,
        key,
        age: (0.0, 0.0),
        mass: 0.0,
    });
}

/// Draws a standing stem with data-driven organic curvature, flared root collar, and buttress
/// roots, plus a visible 3D directional felling notch when `cut` has active axe notches.
#[allow(clippy::too_many_arguments)]
pub(crate) fn standing_stem<F: Fn(DVec3) -> DVec3>(
    out: &mut PhysicsSnapshot,
    tree: &Tree,
    species: &Species,
    to: f64,
    at: &Placing<F>,
    n: usize,
    near_roots: bool,
    cut: Option<(f64, &[(f64, f64)])>,
) {
    let form = species.form;
    let base_r = tree.radius(0.0);
    if near_roots && form.buttress_roots > 0 && tree.dbh >= 0.20 && to > 0.4 {
        let roots = usize::from(form.buttress_roots.min(7)) + usize::from(tree.dbh >= 0.40);
        let phase = hash_signed(at.key ^ 0x77) * TAU;
        for k in 0..roots {
            #[allow(clippy::cast_precision_loss)]
            let a =
                phase + TAU * (k as f64) / (roots as f64) + 0.22 * hash_signed(at.key + k as u64);
            let (s, c) = det::sin_cos(a);
            let top = DVec3::new(c * base_r * 0.42, s * base_r * 0.42, 0.65_f64.min(to * 0.8));
            let spread = 1.35 * form.root_flare;
            let foot = DVec3::new(c * base_r * spread, s * base_r * spread, -0.20);
            rod(
                &mut out.things,
                at,
                (foot, top),
                (base_r * 0.42, base_r * 0.28),
                Made::Log(at.species),
                at.key * 97 + k as u64,
            );
        }
    }

    if let Some((cz, notches)) = cut
        && !notches.is_empty()
        && cz > 0.15
        && cz < to - 0.15
    {
        let r = tree.radius(cz).max(0.04);
        let max_d = notches
            .iter()
            .map(|&(_, d)| d)
            .fold(0.0, f64::max)
            .min(1.85 * r);
        let h_cut = (0.45 * max_d).clamp(0.06, 0.28);
        let z0 = (cz - h_cut).max(0.05);
        let z1 = (cz + h_cut).min(to - 0.05);
        stem_curved(out, tree, form, (0.0, z0), at, 2, true);
        stem_curved(out, tree, form, (z1, to), at, n.max(2), false);
        let (az, _) = notches
            .iter()
            .copied()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0.0, max_d));
        let (sa, ca) = det::sin_cos(az);
        let hinge_r = (r - 0.42 * max_d).max(0.025);
        let shift = DVec3::new(-ca, -sa, 0.0) * (0.42 * max_d);
        let bow = stem_bow(at.key, cz, tree.height, form.trunk_curve);
        rod(
            &mut out.things,
            at,
            (
                bow + shift + DVec3::new(0.0, 0.0, z0),
                bow + shift + DVec3::new(0.0, 0.0, z1),
            ),
            (hinge_r, hinge_r),
            Made::Built,
            at.key * 131 + 1,
        );
        let floor_c = bow + DVec3::new(ca * (r - 0.55 * max_d), sa * (r - 0.55 * max_d), z0 + 0.01);
        let roof_c = bow + DVec3::new(ca * (r * 0.92), sa * (r * 0.92), z1 - 0.01);
        rod(
            &mut out.things,
            at,
            (floor_c, roof_c),
            (0.035_f64.min(r * 0.3), 0.025_f64.min(r * 0.25)),
            Made::Built,
            at.key * 131 + 2,
        );
        return;
    }

    stem_curved(out, tree, form, (0.0, to), at, n, true);
}

fn stem_curved<F: Fn(DVec3) -> DVec3>(
    out: &mut PhysicsSnapshot,
    tree: &Tree,
    form: TreeForm,
    (from, to): (f64, f64),
    at: &Placing<F>,
    n: usize,
    with_flare: bool,
) {
    let mut start = from;
    if with_flare && from < 0.05 && to > 1.2 && form.root_flare > 1.02 {
        let flare_top = 1.25_f64.min(to);
        let ra = tree.radius(0.0).max(0.01) * form.root_flare;
        let rb = tree.radius(flare_top).max(0.008);
        let p0 = DVec3::new(0.0, 0.0, -0.08);
        let p1 = stem_bow(at.key, flare_top, tree.height, form.trunk_curve)
            + DVec3::new(0.0, 0.0, flare_top);
        rod(
            &mut out.things,
            at,
            (p0, p1),
            (ra, rb),
            Made::Log(at.species),
            at.key * 64 + 63,
        );
        start = flare_top;
    }
    let segs = n.max(1);
    #[allow(clippy::cast_precision_loss)]
    let step = (to - start) / segs as f64;
    if step <= 1e-4 {
        return;
    }
    for k in 0..segs {
        #[allow(clippy::cast_precision_loss)]
        let (a, b) = (start + step * k as f64, start + step * (k + 1) as f64);
        let pa = stem_bow(at.key, a, tree.height, form.trunk_curve) + DVec3::new(0.0, 0.0, a);
        let pb = stem_bow(at.key, b, tree.height, form.trunk_curve) + DVec3::new(0.0, 0.0, b);
        let ra = tree.radius(a).max(0.006);
        let rb = tree.radius(b).max(0.004);
        rod(
            &mut out.things,
            at,
            (pa, pb),
            (ra, rb),
            Made::Log(at.species),
            at.key * 64 + k as u64,
        );
    }
}

/// Felled log stem, progressively revealing clean bright peeled sapwood (`Made::Built`) along
/// `debarked` (`0.0..=1.0`) as the player strips its bark.
pub(crate) fn felled_stem<F: Fn(DVec3) -> DVec3>(
    out: &mut PhysicsSnapshot,
    tree: &Tree,
    (from, to): (f64, f64),
    at: &Placing<F>,
    n: usize,
    debarked: f64,
) {
    let frac = debarked.clamp(0.0, 1.0);
    let split = from + (to - from) * frac;
    let draw_span = |out: &mut PhysicsSnapshot, a: f64, b: f64, made: Made, salt: u64| {
        if b - a < 0.02 {
            return;
        }
        let segs = n.max(1);
        #[allow(clippy::cast_precision_loss)]
        let step = (b - a) / segs as f64;
        for k in 0..segs {
            #[allow(clippy::cast_precision_loss)]
            let (z0, z1) = (a + step * k as f64, a + step * (k + 1) as f64);
            let r_scale = if made == Made::Built { 0.94 } else { 1.0 };
            rod(
                &mut out.things,
                at,
                (DVec3::new(0.0, 0.0, z0), DVec3::new(0.0, 0.0, z1)),
                (
                    (tree.radius(z0) * r_scale).max(0.005),
                    (tree.radius(z1) * r_scale).max(0.004),
                ),
                made,
                at.key * 64 + salt + k as u64,
            );
        }
    };
    if frac > 0.01 {
        draw_span(out, from, split, Made::Built, 0);
    }
    if frac < 0.99 {
        draw_span(out, split, to, Made::Log(at.species), 32);
    }
}

/// Draws `foliage` at `origin` into `scene`, each in its species' mesh.
pub fn draw(
    scene: &mut Scene,
    meshes: &crate::part_meshes::PartMeshes,
    origin: DVec3,
    foliage: &[Foliage],
) {
    for f in foliage {
        let Some(mesh) = meshes.foliage(usize::from(f.species), f.mass) else {
            continue;
        };
        scene.add(
            mesh,
            Instance {
                frame: Frame64::new(origin + f.centre, f.turn),
                scale: (f.half * 2.0).as_vec3(),
                material: Material::dielectric([1.0; 3], 0.8),
                heat: Some(creeer_render::SURROUNDINGS),
            },
        );
    }
}
