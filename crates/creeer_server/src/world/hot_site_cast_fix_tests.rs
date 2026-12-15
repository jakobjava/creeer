//! Round-1 fix tests (REVIEW.md 14:02, items 1-3 and 11, server half):
//! severed casting halves keep their alloy law through the server facade,
//! chips worked off a casting stay in the material system (alloy
//! composition, resolvable law, mass closed), and the hinge path resolves
//! a casting's law like every other solid-law reader.

use super::super::trees_tests::{put, wait};
use super::*;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut};

fn bronze_casting(half: DVec3) -> SolidBody {
    let mut solid = SolidBody::from_base(
        SolidBase::Box {
            half,
            surface: FaceSurface::Natural,
        },
        "Cu-Sn-10",
        8659.0,
        None,
    );
    solid.alloy = vec![
        ("copper_c11000".to_owned(), 0.9),
        ("tin_white".to_owned(), 0.1),
    ];
    solid.cooling_rate_k_s = 3.25;
    solid
}

/// Item 11 (hinge): a casting's hinge strength resolves through the same
/// alloy-aware facade as every strike path (before the fix the hinge read
/// `law("Cu-Sn-10") = None` and a casting could never hinge).
#[test]
fn hinge_strength_resolves_for_a_casting() {
    let w = super::super::tests::world();
    let casting = bronze_casting(DVec3::new(0.15, 0.15, 0.025));
    assert!(
        w.workpiece_law_solid(&casting).is_some(),
        "the facade resolves the casting law (control)"
    );
    let hinge = w.hinge_strength(&casting, DVec3::ZERO, DVec3::X);
    assert!(
        hinge.is_some(),
        "hinge section resolves for a casting through the alloy facade, got {hinge:?}"
    );
}

/// Items 1+11 (server facade): severed halves of a casting each resolve
/// `workpiece_law` through the server — the sim copy fix (bonds) plus the
/// facade read, end to end.
#[test]
fn severed_casting_halves_resolve_workpiece_law() {
    let w = super::super::tests::world();
    let lo = creeer_sim::solid::shapes::cell_box(
        DVec3::new(0.0, 0.0, -0.01),
        DVec3::new(0.03, 0.03, 0.01),
        FaceSurface::Natural,
    )
    .expect("lo cell");
    let hi = creeer_sim::solid::shapes::cell_box(
        DVec3::new(0.0, 0.0, 0.01),
        DVec3::new(0.03, 0.03, 0.01),
        FaceSurface::Natural,
    )
    .expect("hi cell");
    let mut casting = SolidBody::from_cells(vec![lo, hi], "Cu-Sn-10", 8659.0, None);
    casting.alloy = vec![
        ("copper_c11000".to_owned(), 0.9),
        ("tin_white".to_owned(), 0.1),
    ];
    casting.cooling_rate_k_s = 3.25;
    let law = w
        .workpiece_law_solid(&casting)
        .expect("the born casting law resolves");
    assert!(
        casting.apply(SolidCut::Sever { a: 0, b: 1 }).changed,
        "the shared-face bond severs"
    );
    let halves = casting.components_with_law(Some(&law));
    assert_eq!(halves.len(), 2, "two halves");
    for half in &halves {
        assert_eq!(half.alloy, casting.alloy, "the half keeps the alloy");
        assert!(
            w.workpiece_law_solid(half).is_some(),
            "workpiece_law resolves on the severed half (no strike refusal)"
        );
    }
}

/// Item 3: chips worked off a casting are laid with the solid's alloy
/// composition (not the synthesised id, which no pack row resolves), the
/// laid matter resolves in the pack, and parent + chips close the mass
/// ledger.
#[test]
fn chips_off_a_casting_carry_its_alloy_and_close_the_mass() {
    let mut w = super::super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);

    let casting = bronze_casting(DVec3::splat(0.1));
    let before = casting.mass();
    let at = feet + east * 0.5 + up * 0.15;
    let body = super::super::solids::body_for_solid(
        &casting,
        at,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("casting body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, casting);
    wait(&mut w, ada, 10);

    // A steel wedge head (the catalogue axe's edge shape) at a hard blow:
    // bronze at f_c_perp 300 MPa still takes a wedge cut at this energy.
    let axe = super::super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Wedge(creeer_sim::items::Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1.0e-5,
        }),
        hardness_pa: 6.0e9,
        material: "steel_hardened".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    };
    let removed = w.work_entity(Some(ada), id, (at + up * 0.4, -up), (800.0, 0.0, &axe));
    assert!(
        removed.is_some_and(|d| d.removed_m3 > 0.0),
        "the wedge must take matter off the casting, got {removed:?} (notes: {:?})",
        w.take_notes()
    );

    // The matter that came off carries the alloy composition on either
    // carrier the contact path lays: loose bulk chips/grit, or a severed
    // flake solid. Both must stay inside the material system.
    let densities = w.items.densities.clone().expect("densities loaded");
    let mut laid_kg = 0.0;
    let mut saw_matter_off = false;
    for (item, _, _) in w.items.laid.values() {
        let creeer_sim::items::Item::Bulk(b) = item else {
            continue;
        };
        saw_matter_off = true;
        laid_kg += b.mass;
        assert_eq!(
            b.composition,
            casting_alloy(),
            "chips carry the casting's alloy composition, not its synthesised id"
        );
        for (name, _) in &b.composition {
            assert!(
                densities.law(name).is_some(),
                "chip constituent {name} resolves in the pack"
            );
        }
        assert!(
            densities
                .alloy_law(&b.composition, b.bulk_density, 3.25)
                .is_some(),
            "the laid alloy resolves a law in the pack"
        );
    }
    for (other_id, solid) in &w.solids.bodies {
        if *other_id == id {
            continue;
        }
        saw_matter_off = true;
        assert_eq!(
            solid.alloy,
            casting_alloy(),
            "a flake severed off the casting keeps its alloy composition"
        );
        assert!(
            w.workpiece_law_solid(solid).is_some(),
            "the flake's law resolves in the pack"
        );
    }
    assert!(saw_matter_off, "the blow took matter off the casting");

    // Mass ledger: remaining solids + laid chips = the casting before.
    let solids_kg: f64 = w.solids.bodies.values().map(SolidBody::mass).sum();
    let after = solids_kg + laid_kg;
    let rel = (after - before).abs() / before;
    println!(
        "chip ledger: {before:.6} kg -> solids {solids_kg:.6} + laid {laid_kg:.6} (rel {rel:e})"
    );
    assert!(
        rel <= 1e-9,
        "mass closes: {before} -> {after} (rel {rel:e})"
    );
}

/// Item 2 (server half): tool friction on a casting resolves through its
/// dominant constituent (steel-on-copper, the packed pair value), never
/// the bare 0 a synthesised id with no friction pair produced — at mu=0
/// the wedge sizing denominator shrank and cuts ran ~2.5x too deep.
#[test]
fn tool_friction_on_a_casting_resolves_through_its_constituent() {
    let w = super::super::tests::world();
    let densities = w.items.densities.clone().expect("densities loaded");
    let casting = bronze_casting(DVec3::splat(0.1));
    let expected = densities
        .friction("steel_hardened", "copper_c11000")
        .expect("steel-on-copper resolves in the pack");
    assert!(expected > 0.4, "packed pair value {expected}");
    assert_eq!(
        w.tool_friction_solid("steel_hardened", &casting),
        expected,
        "server tool friction resolves the constituent pair, not 0"
    );
    assert_eq!(
        densities.friction_for_solid("steel_hardened", &casting),
        Some(expected),
        "the Densities facade resolves the same pair"
    );
    // The pre-fix raw-id read this replaces really was blind:
    assert!(
        densities
            .friction("steel_hardened", &casting.material)
            .is_none(),
        "the synthesised id has no pair (the bug's premise)"
    );
}

fn casting_alloy() -> Vec<(String, f64)> {
    vec![
        ("copper_c11000".to_owned(), 0.9),
        ("tin_white".to_owned(), 0.1),
    ]
}
