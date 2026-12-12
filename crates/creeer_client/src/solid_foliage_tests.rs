//! A felled branch solid keeps its foliage in its own tree's leaf material
//! (split from `solid_view_tests` for the 400-line rule).

use creeer_math::glam::{DQuat, DVec3};
use creeer_render::Material;
use creeer_sim::solid::{SolidBase, SolidBody, StemRing};

/// A felled branch solid keeps its foliage: clusters hang on its pith at mid-branch
/// fractions, posed with the body, in its own tree's leaf material (never the plain
/// white dielectric whose (1,1,1) decodes as maximum warm shift — the 2026-12-11
/// "super bright leaves" bug).
#[test]
#[allow(clippy::cast_possible_truncation)] // colour variation to the instance word
fn a_down_branch_draws_its_foliage_in_its_trees_own_material() {
    let sp = &species()[2];
    let seed = 4242u64;
    let solid = stem(&sp.wood);
    let pith: Vec<DVec3> = solid.pith.clone();
    let pose_pos = DVec3::new(100.0, 200.0, 300.0);
    let pose_turn = DQuat::from_rotation_y(0.7);
    let mut out = crate::physics_sandbox::PhysicsSnapshot::default();
    crate::solid_foliage::emit_branch_foliage(
        &mut out,
        pose_pos,
        pose_turn,
        &pith,
        seed,
        2,
        sp.form.color_variation.clamp(0.0, 0.35) as f32,
        crate::tree_draw::Mass::Clump,
        pose_pos + DVec3::X,
    );
    assert_eq!(out.foliage.len(), 2, "two hang clusters on the branch");
    let expect_mat = Material::tree(
        crate::tree_draw::standing_tone(seed),
        1.0,
        sp.form.color_variation.clamp(0.0, 0.35) as f32,
    );
    for f in &out.foliage {
        assert_eq!(
            crate::tree_draw::foliage_material(f.seed, f.variation),
            expect_mat,
            "foliage material is not the tree's own"
        );
    }
    // Centres lie on the branch (posed pith points), moving with the body pose.
    for f in &out.foliage {
        let local = pose_turn.conjugate() * (f.centre - pose_pos);
        let on_pith = pith.windows(2).any(|w| {
            let ab = w[1] - w[0];
            let t = ((local - w[0]).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            (w[0] + ab * t - local).length() < 1e-6
        });
        assert!(on_pith, "cluster centre {local} off the branch pith");
    }
}

fn stem(material: &str) -> SolidBody {
    let rings = [(0.0, 0.16), (0.7, 0.15), (1.4, 0.145), (2.1, 0.14)]
        .into_iter()
        .map(|(z, radius)| StemRing {
            center: DVec3::new(0.0, 0.0, z),
            radius,
        })
        .collect();
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings,
            sides: 10,
            bark: true,
            r#gen: creeer_sim::solid::STEM_GEN,
        },
        material,
        450.0,
        Some(DVec3::Z),
    )
}

fn species() -> Vec<creeer_sim::trees::Species> {
    creeer_sim::trees::species::load(&creeer_data::Data::base()).expect("the species")
}

