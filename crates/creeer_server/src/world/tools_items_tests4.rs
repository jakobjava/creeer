//! W3-4 T1 split from `tools_items_tests` for the 400-line limit
//! (g3-peel-species: the peel-measurement correction grew it ~30
//! lines): the spawned-vs-made axe equivalence proof; staging
//! helpers stay in `tools_items_tests`.

use super::made_tools_tests::made_axe;
use super::tools_items_tests::{held_swing, log_and_ada, steel_axe, strike_once};
use super::trees_tests::{put, wait};
use super::*;
use creeer_sim::items::Item;
use creeer_sim::solid::{SolidBase, SolidBody, StemRing};

#[test]
fn a_spawned_axe_and_a_made_axe_cut_a_log_the_same() {
    // T1: at this staging the steel blow grazes the log top and peels the
    // spruce bark to its law thickness (8 mm, measured along the surface
    // normal below; ADR-0048's 10–20 mm square-blow notch band is pinned
    // in the sim sizing suite, where the blow is square by construction),
    // and removes its patch-geometry share (~2x) more per blow than a
    // bound chert axe from the mirrored stance (below).
    let (mut w, ada, id, at, _way) = log_and_ada();
    steel_axe(&mut w, ada);
    wait(&mut w, ada, 30);
    let steel_energy = held_swing(&w, ada).energy;
    let before = w.solids.bodies[&id].volume();
    strike_once(&mut w, ada, Some(id), at);
    let steel_vol = before - w.solids.bodies[&id].volume();
    // Bite inset along the surface normal at the struck station, against
    // an uncut reference stem cast on the same ray (the facet apothem
    // cancels). The former measurement cast along the swing's way: at
    // this grazing staging that projects a peel's true inset by
    // 1/|aim·normal| (25 mm along the way for the law's 8 mm bark), so
    // the band it checked was the projection, not the bite.
    let depth = {
        let solid = &w.solids.bodies[&id];
        let uncut = SolidBody::from_base(
            SolidBase::CurvedStem {
                rings: vec![
                    StemRing {
                        center: DVec3::new(0.0, 0.0, -0.6),
                        radius: 0.15,
                    },
                    StemRing {
                        center: DVec3::new(0.0, 0.0, 0.6),
                        radius: 0.15,
                    },
                ],
                sides: 12,
                bark: true,
                r#gen: creeer_sim::solid::STEM_GEN,
            },
            "spruce_green",
            8000.0,
            Some(DVec3::Z),
        );
        let feet = w.ground_under(w.spawn());
        let up = feet.normalize();
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, east);
        let inv = turn.conjugate();
        let surf_local = inv * (up * 0.15);
        let radial = surf_local.normalize();
        let origin = surf_local + radial * 1.0;
        let hit = solid
            .raycast(origin, -radial, 3.0)
            .expect("the bitten face");
        let reference = uncut.raycast(origin, -radial, 3.0).expect("the uncut face");
        (reference.point - hit.point).dot(radial)
    };
    println!(
        "spawned steel axe: {steel_energy:.0} J, removed {steel_vol:.3e} m³, depth {depth:.3} m"
    );
    // The blow grazes and peels ("peeled bark"): inset = spruce's law
    // bark thickness, 8 mm, ±2 mm for the facet the cast crosses.
    assert!(
        (0.006..=0.010).contains(&depth),
        "peel inset {depth} m outside spruce bark 8 mm +- facet tolerance"
    );
    // The bound chert axe on a fresh log, put in the hands instead.
    w.apply(&Command::Drop, Some(ada)).unwrap();
    // Stand by the fresh log exactly as by the first (0.35 m from its
    // axis, axe down for the teleport): the equivalence is the tool's,
    // not the stance's — from this stance the steel blow grazes and
    // peels, and the made axe must do the same work from it.
    {
        let feet = w.ground_under(w.spawn());
        let up = feet.normalize();
        let (_east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        let spot = w.ground_under(feet - north * 1.55);
        put(&mut w, ada, spot);
        wait(&mut w, ada, 30);
    }
    w.put_in_hands(ada, Item::Made(Box::new(made_axe())))
        .expect("in the hands");
    // A full swing cycle from the steel blow before the stone one may begin.
    wait(&mut w, ada, 150);
    // A fresh log beside the first:
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let fresh = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: creeer_sim::solid::STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let centre2 = feet - north * 1.2 + up * 0.15;
    let body2 = super::solids::body_for_solid(
        &fresh,
        centre2,
        creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, east),
        w.items.densities.as_ref(),
    )
    .expect("log body");
    let id2 = w.add_body(body2, None);
    w.solids.bodies.insert(id2, fresh);
    wait(&mut w, ada, 30);
    let stone_energy = held_swing(&w, ada).energy;
    let before2 = w.solids.bodies[&id2].volume();
    strike_once(&mut w, ada, Some(id2), centre2 + up * 0.15);
    let stone_vol = before2 - w.solids.bodies[&id2].volume();
    let ratio = steel_vol / stone_vol;
    println!("made chert axe: {stone_energy:.0} J, removed {stone_vol:.3e} m³, ratio {ratio:.2}");
    // Both blows graze and peel the same law layer (8 mm spruce bark)
    // from the mirrored stance, so per-blow volume is patch geometry,
    // not energy scaling: patch radius (edge x1.6, clamped [0.10, 0.28] m)
    // is 0.144 m for the catalogue 90 mm edge and the 0.10 m floor for
    // the made flake's 50 mm edge — area ratio ~2x (measured 1.89 with
    // facet targeting). The floor 1.5 covers that targeting variance;
    // the ceiling keeps the former open-ended spread guard (ADR-0048's
    // measured table; Saraydar & Shimada's "over 6x" is open-ended).
    assert!(
        (1.5..=8.5).contains(&ratio),
        "steel/stone per-blow ratio {ratio} outside the measured spread"
    );
}
