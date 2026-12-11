//! Hinge felling physics (ADR-0047): a notched stem goes over when its lean, bow, crown and
//! wind overturning beats the plastic stress block of what is left — at about a tenth of the
//! diameter of hinge for a leaning tree, backwards against a back lean, and only very deep
//! for a single notch in a vertical stem.

use super::chop::{self, Cut};
use super::section::{Notch, Section};
use super::tests::forest;
use super::tests_cut::steel_axe;
use super::*;
use std::f64::consts::PI;

/// A straight spruce of 30 cm leaning `tilt_deg` toward +x (negative: away from +x), no bow,
/// no branches: its load is its lean alone, so hinge crossings read off cleanly.
fn leaning_spruce(tilt_deg: f64) -> Tree {
    let (forest, _) = forest();
    let mut tree = Tree::stem_only(&forest.species[0], 0.3);
    tree.tilt = creeer_math::glam::DVec2::new(creeer_math::det::tan(tilt_deg.to_radians()), 0.0);
    tree
}

/// The hinge thickness (share of the diameter) at which a face notch `face` deep from azimuth
/// `face_az` plus a back cut from the opposite side first lets go, scanning from thick to
/// thin; and the fall way then. `None` if it still stands at 1 %.
fn hinge_crossing(
    tree: &Tree,
    species: &Species,
    face: f64,
    face_az: f64,
    wind: DVec3,
) -> Option<(f64, f64, creeer_math::glam::DVec2)> {
    let r = tree.radius(0.5);
    let d = 2.0 * r;
    let (w, at) = tree.load_at(species, 0.5, wind);
    for k in (1..=60).rev() {
        #[allow(clippy::cast_precision_loss)]
        let t = f64::from(k) / 60.0; // hinge share of the diameter, 1.00 down to 0.017
        let back = d - face * d - t * d;
        if back < 0.0 {
            continue;
        }
        let sec = Section::cut(
            r,
            &[
                Notch {
                    azimuth: face_az,
                    depth: face * d,
                },
                Notch {
                    azimuth: face_az + PI,
                    depth: back,
                },
            ],
        )?;
        let used = sec.utilisation(w, at, species.bending, species.compression);
        if used >= 1.0 {
            let (_, way) = sec.hinge(at);
            return Some((t, used, way));
        }
    }
    None
}

#[test]
fn hinge_goes_over_at_about_a_tenth_of_the_diameter_with_forward_lean() {
    // Felling practice leaves a hinge about a tenth of the diameter thick (Foderi et al.
    // 2026, Forests 17:1272, and the BC/NZ guidelines it cites), because past that the
    // overturning moment beats what the holding wood carries. With a face notch a third
    // deep and a 2° forward lean (the middle of these trees' lean, `spine::mesh_lean`), the
    // plastic block must cross in that neighbourhood: thick hinges stand, thin ones go.
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    let tree = leaning_spruce(2.0);
    let (w, at) = tree.load_at(spruce, 0.5, DVec3::ZERO);
    let (t, used, way) = hinge_crossing(&tree, spruce, 1.0 / 3.0, 0.0, DVec3::ZERO)
        .expect("a 2° forward lean goes over on a thinning hinge");
    println!(
        "2° lean: load {w:.0} N at ({:.3},{:.3}), hinge {t:.3} of D (used {used:.2})",
        at.x, at.y
    );
    assert!((0.04..=0.18).contains(&t), "hinge share {t}");
    assert!(way.x > 0.9, "toward the face notch: {way}");
}

#[test]
fn steeper_forward_lean_goes_earlier_and_a_vertical_tree_stands_on_its_hinge() {
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    let go = |deg: f64| {
        hinge_crossing(&leaning_spruce(deg), spruce, 1.0 / 3.0, 0.0, DVec3::ZERO).map(|(t, ..)| t)
    };
    let (vertical, two, four) = (go(0.0), go(2.0), go(4.0));
    println!("hinge crossings: vertical {vertical:?}, 2° {two:?}, 4° {four:?}");
    // A perfectly vertical stem balanced on its hinge is real (it wants a wedge); a few
    // degrees of lean brings the crossing up toward the customary tenth.
    assert!(vertical.is_none_or(|t| t <= 0.06), "{vertical:?}");
    assert!(
        two.is_some_and(|t| (0.04..=0.18).contains(&t)) && four > two,
        "{two:?} {four:?}"
    );
}

#[test]
fn back_lean_tips_backwards_not_into_the_notch() {
    // A face notch cut on the side away from the lean: once the section weakens enough the
    // lean's moment wins and it goes over backwards, against the notch. A feller reads this
    // as back lean and wedges or pulls; the physics must not follow the notch blindly.
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    let tree = leaning_spruce(-2.0);
    let (t, _, way) =
        hinge_crossing(&tree, spruce, 1.0 / 3.0, 0.0, DVec3::ZERO).expect("it goes somewhere");
    println!("back lean: hinge {t:.3}, way {way}");
    assert!(way.x < -0.9, "backwards, away from the notch: {way}");
    // And chopping only from the notch side, a back-leaning stem likewise goes backwards.
    let r = tree.radius(0.5);
    let (w, at) = tree.load_at(spruce, 0.5, DVec3::ZERO);
    let mut depth = None;
    for k in 1..=99 {
        #[allow(clippy::cast_precision_loss)]
        let d = f64::from(k) / 100.0 * 2.0 * r;
        let sec = Section::cut(
            r,
            &[Notch {
                azimuth: 0.0,
                depth: d,
            }],
        )
        .unwrap();
        if sec.utilisation(w, at, spruce.bending, spruce.compression) >= 1.0 {
            depth = Some(sec.hinge(at));
            break;
        }
    }
    let (_, way) = depth.expect("a deep enough single notch still goes over");
    assert!(way.x < -0.9, "single notch, back lean: {way}");
}

#[test]
fn a_single_notch_in_a_vertical_stem_stands_until_very_deep() {
    // Real, and the player's complaint inverted: from one side only, with nothing bearing
    // the stem over, the disc-minus-segment must be cut most of the way through before the
    // shifted centroid's moment spends the plastic block (was 89 % under the elastic rule).
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    let tree = leaning_spruce(0.0);
    let r = tree.radius(0.5);
    let (w, at) = tree.load_at(spruce, 0.5, DVec3::ZERO);
    let mut crossing = None;
    for k in 1..=99 {
        #[allow(clippy::cast_precision_loss)]
        let frac = f64::from(k) / 100.0;
        let sec = Section::cut(
            r,
            &[Notch {
                azimuth: 0.0,
                depth: frac * 2.0 * r,
            }],
        )
        .unwrap();
        if sec.utilisation(w, at, spruce.bending, spruce.compression) >= 1.0 {
            crossing = Some(frac);
            break;
        }
    }
    let frac = crossing.expect("it goes before it is through");
    println!("vertical single notch crosses at {frac:.2} of the diameter");
    assert!((0.80..1.0).contains(&frac), "{frac}");
}

#[test]
fn wind_overrides_the_notch_on_a_balanced_hinge() {
    // The same hinge that stands in still air goes with a 10 m/s wind against the notch:
    // the crown drag's moment (drag on the outline, `wind_on_crown`) dwarfs the lean.
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    let tree = leaning_spruce(0.0);
    let still = hinge_crossing(&tree, spruce, 1.0 / 3.0, 0.0, DVec3::ZERO);
    let windy = hinge_crossing(&tree, spruce, 1.0 / 3.0, 0.0, DVec3::new(-10.0, 0.0, 0.0))
        .expect("wind against the notch brings it down backwards");
    println!("still {still:?}, windy {}", windy.0);
    assert!(
        windy.2.x < -0.9,
        "with the wind, against the notch: {}",
        windy.2
    );
    assert!(
        still.is_none_or(|(t, ..)| windy.0 > t),
        "wind takes it on a thicker hinge: {still:?} vs {}",
        windy.0
    );
}

#[test]
fn the_skeleton_centreline_is_the_bow_the_load_carries() {
    // The frame contract `load_at` rests on, on the one skeleton (ADR-0046 addendum
    // 2026-12-10; replaces the old world_spine/bow_max pair): a grown tree's bow is its
    // scaled centreline's offset at mid-height, its centreline stands on the axis at the
    // base, and the lean tilt's magnitude is the tangent of `mesh_lean`'s angle.
    use super::spine;
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    for seed in [3u64, 12345, 987654321] {
        let tree = Tree::grow(spruce, seed, 0.3);
        let mid = tree.centreline_at(tree.height * 0.5);
        assert!(
            (mid.truncate() - tree.bow).length() < 1e-9,
            "seed {seed}: centreline {} vs bow {}",
            mid.truncate(),
            tree.bow
        );
        // At the buried first ring (u = 0) the centreline is exactly on the axis; at the
        // ground (z = 0, interpolated towards the 4 cm ring) the gnarl wiggle, proportional
        // to u, is under 5 mm.
        let buried = tree.centreline_at(-0.45);
        assert!(
            buried.truncate().length() < 1e-12,
            "seed {seed}: centreline at the buried ring {}",
            buried.truncate()
        );
        let foot = tree.centreline_at(0.0);
        assert!(
            foot.truncate().length() < 0.005,
            "seed {seed}: centreline at the base {}",
            foot.truncate()
        );
        assert!((foot.z).abs() < 1e-9, "along the stem: {}", foot.z);
        // The bow's shape, against the skeleton spine law itself (sin(πu) + 0.28u²,
        // `skeleton_grow::spine_at`) rather than the mid-height definition alone:
        // offsets at quarter heights share one direction (the gnarl wiggle is a small
        // perpendicular perturbation on spruce) and follow the law's ratios.
        let q1 = tree.centreline_at(tree.height * 0.25).truncate();
        let q3 = tree.centreline_at(tree.height * 0.75).truncate();
        let shape = |u: f64| creeer_math::det::sin(std::f64::consts::PI * u) + 0.28 * u * u;
        let (m1, m2, m3) = (q1.length(), mid.truncate().length(), q3.length());
        assert!(m1 > 0.01, "seed {seed}: quarter bow {m1}");
        assert!(
            (m2 / m1 - shape(0.5) / shape(0.25)).abs() < 0.35,
            "seed {seed}: mid/quarter bow ratio {} vs law {}",
            m2 / m1,
            shape(0.5) / shape(0.25)
        );
        assert!(
            (m3 / m1 - shape(0.75) / shape(0.25)).abs() < 0.3,
            "seed {seed}: three-quarter/quarter bow ratio {} vs law {}",
            m3 / m1,
            shape(0.75) / shape(0.25)
        );
        assert!(
            q1.normalize().dot(q3.normalize()) > 0.85,
            "seed {seed}: bow direction steady {q1} vs {q3}"
        );
        // The lean angles themselves (`mesh_lean`'s two rotations), turned through
        // `gravity_tilt`'s frame change by hand: tilt = (−tan b, −tan a / cos b).
        let tilt = spine::gravity_tilt(seed, spruce.form.trunk_curve);
        let scale = (0.45 + spruce.form.trunk_curve * 28.0).min(1.45);
        let (a, b) = (
            spine::hash_signed(seed ^ 0x11) * 0.044 * scale,
            spine::hash_signed(seed ^ 0x29) * 0.044 * scale,
        );
        let expect = creeer_math::glam::DVec2::new(
            -creeer_math::det::tan(b),
            -creeer_math::det::tan(a) / creeer_math::det::cos(b),
        );
        assert!(
            (tilt - expect).length() < 1e-12,
            "seed {seed}: tilt {tilt} vs {expect}"
        );
    }
}

#[test]
fn a_grown_spruce_with_a_forward_lean_goes_over_on_about_a_tenth_hinge() {
    // The task's tree, grown whole (crown asymmetry, lean and bow as the forest draws them):
    // the first seed whose load bears 0.18–0.50 m ahead of its stem axis, face notch cut
    // toward that bearing. Felling guides leave about D/10 of hinge (Foderi et al. 2026);
    // a grown tree's own lean does the same work here.
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    let mut found = None;
    for seed in 0..500u64 {
        let tree = Tree::grow(spruce, seed, 0.3);
        let (_, at) = tree.load_at(spruce, 0.5, DVec3::ZERO);
        if !(0.18..0.50).contains(&at.length()) {
            continue;
        }
        let az = creeer_math::det::atan2(at.y, at.x);
        if let Some((t, _, way)) = hinge_crossing(&tree, spruce, 1.0 / 3.0, az, DVec3::ZERO) {
            found = Some((seed, at, t, way));
            break;
        }
    }
    let (seed, at, t, way) = found.expect("a leaning grown spruce in 500 seeds");
    let dir = at.normalize();
    println!("grown spruce seed {seed}: load at {at}, hinge {t:.3} of D, way {way}");
    assert!((0.04..=0.18).contains(&t), "hinge share {t}");
    assert!(way.dot(dir) > 0.9, "toward its lean: {way} vs {dir}");
}

#[test]
fn conventional_face_and_back_cut_blows_for_a_steel_axe() {
    // Measured felling, both cuts: face notch a third deep, then the back cut until the
    // hinge lets go (seed 3's spruce, near-vertical — the calibration tree of
    // `a_steel_axe_fells_...`, whose single-side count stands as the through-cut proxy).
    // The count is the wood removed divided by the wood a blow takes (`chop::chopped`):
    // face and back wedges only, no through-cut.
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    let tree = Tree::grow(spruce, 3, 0.3);
    let (energy, edge) = steel_axe();
    let per_blow = chop::chopped(energy, edge, spruce.across);
    let r = tree.radius(0.5);
    let d = 2.0 * r;
    let mut cut = Cut::at(0.5);
    let mut blows = 0u32;
    while cut.notches(r).first().map_or(0.0, |n| n.depth) < d / 3.0 {
        cut.chop(0.0, per_blow);
        blows += 1;
    }
    let face_blows = blows;
    loop {
        cut.chop(PI, per_blow);
        blows += 1;
        if tree
            .at_cut(spruce, &cut, DVec3::ZERO)
            .is_none_or(|(u, ..)| u >= 1.0)
        {
            break;
        }
        assert!(blows < 100_000, "never fell");
    }
    let back = cut.notches(r)[1].depth;
    println!(
        "conventional: {face_blows} face + {} back = {blows} blows (back {:.0} % through, hinge {:.0} % of D)",
        blows - face_blows,
        100.0 * back / d,
        100.0 * (d - d / 3.0 - back) / d
    );
    // Near-vertical, so the hinge had to thin to a few percent: 84 blows of the steel axe
    // (16 face, 68 back) at this calibration — inside the measured felling pace (125–175
    // chops in five minutes' work including wedging and clearing, Glaser 1954), the cuts
    // alone being the smaller share.
    assert!((70..=110).contains(&blows), "{blows}");
    let hinge = (d - d / 3.0 - back) / d;
    assert!((0.02..=0.08).contains(&hinge), "hinge share {hinge}");
}
