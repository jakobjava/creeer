//! Review fixes for W3-10 `beam-cut` (REVIEW.md blockers 1-3, minors 4 and 9): a set post keeps
//! every element on its part solid, a rolled blade splits a board along the grain without
//! severing it across, repeated blows do not grow the struck member's collision hulls, and a
//! removal too small for the old chip threshold still lays its chips (its mass goes somewhere, LAWS 3).

use super::building_cut_tests::{board, laid_bulk, mid_element, mid_face, total_volume};
use super::building_tests::{centre, wait};
use super::tests::world;
use super::*;
use creeer_math::glam::DVec3;
use creeer_sim::items::{Form, Item, Piece};
use creeer_sim::solid::{STEM_GEN, STEM_SIDES, SolidBase, SolidBody, StemRing};

/// A three-ring spruce stem carrying `heat`: cells either side of z = 0, so
/// a station split at 0 partitions it (for the sever heat test in
/// `building_cut_tests`, which is at the 400-line limit).
pub(super) fn three_ring_stem(heat: creeer_sim::heat_state::SolidHeat) -> SolidBody {
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: [-0.6, 0.0, 0.6]
                .iter()
                .map(|&z| StemRing {
                    center: DVec3::new(0.0, 0.0, z),
                    radius: 0.15,
                })
                .collect(),
            sides: STEM_SIDES,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    solid.heat = heat;
    solid
}

/// One blow of `energy` J from the locked axe head at (`at`, `way`).
fn blow(
    w: &mut ServerWorld,
    ada: EntityId,
    id: EntityId,
    energy: f64,
    at: DVec3,
    way: DVec3,
) -> Option<f64> {
    let locked = w.lock_head(ada).expect("the axe head");
    w.work_entity(Some(ada), id, (at, way), (energy, 10.0, &locked))
        .map(|d| d.removed_m3)
}

/// The member elements of `id` and whether each is mapped to a part.
fn mapping(w: &ServerWorld, id: EntityId) -> Vec<(usize, bool)> {
    let i = w.index(id).expect("built");
    let s = &w.world.bodies[i].structure;
    let parts = w.building.part_solids.get(&id).cloned().unwrap_or_default();
    (0..s.element_count())
        .filter(|&e| s.member(e).is_some())
        .map(|e| (e, parts.iter().any(|p| p.elements.contains(&e))))
        .collect()
}

#[test]
fn a_turned_blade_splits_a_board_along_its_grain_without_severing_it() {
    // A rolled blade (edge along the grain, GS-3) at 100 J on a board that
    // already carries a crosswise notch at mid-span (so its solid's
    // cells are subdivided along the grain): the contact opens a
    // longitudinal kerf along the whole board (1.2 mm x 2 m x 50 mm =
    // 1.2e-4 m3 less the notch's overlap) and the solid falls into two
    // strips side by side along the grain. That is not a crosswise
    // sever: no element breaks or is cut, the part stays one part, and
    // a later blow aimed at a strip's remaining face still bites.
    // (Aiming the first blow at the mid node of a virgin board hides
    // the fault: its two strip cells' centroids stand either side of
    // no station, so a station partition finds nothing to move.)
    let (mut w, ada, id) = board();
    let (at, way) = face_at(&w, id, 0.5);
    let notched = blow(&mut w, ada, id, 100.0, at, way).expect("the notch blow");
    assert!(notched > 0.0, "the notch blow removed nothing");
    wait(&mut w, ada, 2);
    // Turn the held axe (haft onto the board's grain) through the hands
    // (GS-3): the edge locked along the haft then lies along the grain
    // at the blows below, as the deleted blade mode once commanded.
    // Every number under it stays.
    let axis = {
        let s = &w.world.bodies[w.index(id).unwrap()].structure;
        let e = (0..s.element_count())
            .find_map(|e| s.member(e))
            .expect("a member");
        (s.position[e.1] - s.position[e.0]).normalize()
    };
    super::tools_items_tests3::steer_haft_along(&mut w, ada, axis);
    let elements0 = w.world.bodies[w.index(id).unwrap()]
        .structure
        .element_count();
    // The turned blow lands on a fresh strip face at mid-span (not in
    // the notch's groove, whose floor would shorten the crack patch).
    let e0 = mid_element(&w, id);
    let frame0 = w.world.bodies[w.index(id).unwrap()]
        .structure
        .member_frame(e0)
        .expect("frame");
    let (at, way) = mid_face(&w, id);
    let at = at + frame0.y * (0.5 * frame0.half[0]);
    let chips0 = laid_bulk(&w);
    let removed = blow(&mut w, ada, id, 100.0, at, way).expect("a blow on the board");
    assert!(
        removed > 1.1e-4 && removed < 1.3e-4,
        "kerf volume {removed} m3 (1.2 mm over the 2 m x 50 mm face, less the notch)"
    );
    assert!(
        (laid_bulk(&w) - chips0 - removed * 800.0).abs() <= 1e-9,
        "chips {} kg vs removed {} kg",
        laid_bulk(&w) - chips0,
        removed * 800.0
    );
    assert!(
        !w.take_notes().iter().any(|(_, n)| n == "cut through"),
        "an along-grain split is no crosswise sever"
    );
    {
        let i = w.index(id).expect("built");
        let s = &w.world.bodies[i].structure;
        assert_eq!(
            s.element_count(),
            elements0,
            "the split added or dropped elements"
        );
        assert_eq!(s.elements_broken(), 0, "an element broke across");
    }
    let parts = w.building.part_solids.get(&id).expect("its part solid");
    assert_eq!(parts.len(), 1, "the part was partitioned by station");
    let part = &parts[0];
    assert!(
        mapping(&w, id).iter().all(|(_, mapped)| *mapped),
        "elements unmapped after the split: {:?}",
        mapping(&w, id)
    );
    // Two strips side by side: at least two components, and each
    // substantial one spans the struck station along the grain.
    let comps = part.solid.components_with_law(None);
    let total: f64 = comps.iter().map(|c| c.volume()).sum();
    let spanning = comps
        .iter()
        .filter(|c| {
            c.volume() > 0.01 * total && c.bounds().is_some_and(|(lo, hi)| lo.z < 1.0 && hi.z > 1.0)
        })
        .count();
    assert!(
        comps.len() >= 2 && spanning >= 2,
        "{} components, {spanning} spanning the struck station",
        comps.len()
    );
    // A later turned blow, aimed at a strip's remaining face, bites.
    let e = mid_element(&w, id);
    let frame = w.world.bodies[w.index(id).unwrap()]
        .structure
        .member_frame(e)
        .expect("frame");
    let (at2, way2) = face_at(&w, id, 0.75);
    let at2 = at2 - frame.y * (0.25 * frame.half[0]);
    let again = blow(&mut w, ada, id, 100.0, at2, way2).expect("a later blow still lands");
    assert!(again > 0.0, "the later blow removed nothing");
    assert!(
        !w.take_notes().iter().any(|(_, n)| n == "cut through"),
        "the second along-grain blow severed across"
    );
    assert_eq!(
        w.world.bodies[w.index(id).unwrap()]
            .structure
            .elements_broken(),
        0,
        "an element broke across at the second blow"
    );
    assert!(
        mapping(&w, id).iter().all(|(_, mapped)| *mapped),
        "elements unmapped after the second blow: {:?}",
        mapping(&w, id)
    );
}

/// The surface point and inward way on `id`'s struck face at station
/// `station` (m along its element chain from its start).
fn face_at(w: &ServerWorld, id: EntityId, station: f64) -> (DVec3, DVec3) {
    let i = w.index(id).expect("built");
    let s = &w.world.bodies[i].structure;
    let elements: Vec<usize> = (0..s.element_count())
        .filter(|&e| s.member(e).is_some())
        .collect();
    let chain = super::building_cut::part_chain(s, &elements);
    let link = chain
        .iter()
        .find(|l| station >= l.s0 && station <= l.s1)
        .or_else(|| chain.last())
        .expect("a chain");
    let frame = s.member_frame(link.e).expect("a member frame");
    let t = if link.s1 > link.s0 {
        ((station - link.s0) / (link.s1 - link.s0)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let on_axis = s.position[link.a] + (s.position[link.b] - s.position[link.a]) * t;
    (on_axis + frame.z * frame.half[1], -frame.z)
}

#[test]
fn a_set_post_keeps_every_element_on_its_part_solid() {
    // Setting a post puts a node every 0.1 m into its buried length
    // (`bury_member`): each split half is a new last element of the
    // structure and must join the part solid its parent belongs to, or
    // those elements map to no part, cannot be struck, and the chain
    // of the part that can be struck is compressed to a fraction of
    // the pole, so its notch lands at the wrong station.
    use creeer_terrain::edits::{Brush, Edit};
    let mut w = world();
    w.creative = true;
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let me = centre(&w, ada);
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let ground = w.ground_under(me + east * 1.5);
    w.terrain.edit(Edit::Dig(Brush::Sphere {
        center: ground,
        radius: 0.3,
    }));
    let rod = Item::Piece(
        Piece::solid(
            "spruce_green",
            800.0,
            Form::Rod {
                radius: 0.05,
                length: 2.0,
            },
        ),
        Vec::new(),
    );
    // Its foot 0.28 m down in the hole, upright (as in the post test).
    let id = w.add_item(rod, ground - up * 0.28 + up, false);
    let i = w.index(id).expect("there");
    w.world.bodies[i].structure.orientation[0] =
        creeer_math::glam::DQuat::from_rotation_arc(DVec3::X, up);
    w.set_post(id).expect("set");
    let unmapped: Vec<usize> = mapping(&w, id)
        .iter()
        .filter(|(_, mapped)| !*mapped)
        .map(|(e, _)| *e)
        .collect();
    assert!(unmapped.is_empty(), "elements off every part: {unmapped:?}");
    // The part's chain runs the pole's whole 2 m, not the part of it a
    // compressed chain of its un-split remainder would reach.
    {
        let i = w.index(id).unwrap();
        let s = &w.world.bodies[i].structure;
        let parts: Vec<usize> = w.building.part_solids[&id][0].elements.clone();
        let chain = super::building_cut::part_chain(s, &parts);
        let total = chain.last().map_or(0.0, |l| l.s1);
        assert!(
            (total - 2.0).abs() < 1e-6,
            "the part chain runs {total} m of the 2 m pole"
        );
    }
    // A blow on the topmost element notches the pole at that element's
    // own station: the slice there loses its segment (a wedge a few mm
    // deep in a 100 mm pole: over 1 % of the 7.85e-3 m2 circle).
    super::tools_items_tests::steel_axe(&mut w, ada);
    wait(&mut w, ada, 30);
    let (e_top, at, way, station) = {
        let i = w.index(id).unwrap();
        let s = &w.world.bodies[i].structure;
        let members: Vec<usize> = (0..s.element_count())
            .filter(|&e| s.member(e).is_some())
            .collect();
        let chain = super::building_cut::part_chain(s, &members);
        let link = chain
            .iter()
            .max_by(|x, y| {
                let h = |l: &super::building_cut::Link| {
                    0.5 * (s.position[l.a] + s.position[l.b]).dot(up)
                };
                h(x).total_cmp(&h(y))
            })
            .expect("the top link");
        let fr = s.member_frame(link.e).expect("a frame");
        let mid = 0.5 * (s.position[link.a] + s.position[link.b]);
        (
            link.e,
            mid + fr.z * fr.half[1],
            -fr.z,
            0.5 * (link.s0 + link.s1),
        )
    };
    let removed = blow(&mut w, ada, id, 100.0, at, way)
        .unwrap_or_else(|| panic!("a blow on element {e_top} at {at:?}"));
    assert!(removed > 0.0, "the blow on element {e_top} removed nothing");
    let part = &w.building.part_solids[&id][0];
    let cs = part
        .solid
        .slice_section(DVec3::new(0.0, 0.0, part.origin_z + station), DVec3::Z)
        .expect("a slice at the aimed station");
    let virgin = std::f64::consts::PI * 0.05 * 0.05;
    assert!(
        cs.area < 0.99 * virgin,
        "slice at the aimed station {station:.3} m keeps {} of {} m2: the notch landed elsewhere",
        cs.area,
        virgin
    );
    let _ = total_volume(&w, id);
}

#[test]
fn repeated_blows_do_not_grow_the_struck_members_hulls() {
    // The notch hull refresh replaces the struck element's half hulls
    // with the edited solid's cell hulls for each half. Replacing one
    // hull and inserting the rest without retiring the previous
    // extras grows the body's shapes (and phantom collision hulls)
    // whenever a half's cells make more than one hull: measured on
    // this pole at 10 J a blow (its solid's cells run 1-6 as the notch
    // deepens), the old refresh took the body from 4 shapes to 16 by
    // the eighth blow. Retiring the half's stale hulls first holds the count at the hulls the
    // half's cells actually make (within 2 of the 4 the pole was born with).
    use super::building_tests::pole;
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    super::tools_items_tests::steel_axe(&mut w, ada);
    let me = centre(&w, ada);
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let ground = w.ground_under(me + east * 1.2);
    let id = w.add_item(pole(), ground + up * 0.03, true);
    w.make_built(id).expect("a member");
    wait(&mut w, ada, 30);
    super::tools_items_tests3::blade_upright(&mut w, ada);
    let held = super::tools_items_tests3::held_turn(&w, ada);
    let shapes0 = w.world.bodies[w.index(id).unwrap()].shapes.len();
    for b in 1..=8 {
        let (at, way) = face_at(&w, id, 0.4);
        let removed = blow(&mut w, ada, id, 10.0, at, way).expect("a blow");
        assert!(removed > 0.0, "blow {b} removed nothing");
        assert!(
            !w.take_notes().iter().any(|(_, n)| n == "cut through"),
            "severed at blow {b} (10 J severs this pole at the eleventh)"
        );
        super::tools_items_tests3::steer_held_turn(&mut w, ada, held, 2);
    }
    let shapes8 = w.world.bodies[w.index(id).unwrap()].shapes.len();
    assert!(
        shapes8 <= shapes0 + 2,
        "hulls grew from {shapes0} at birth to {shapes8} after eight blows"
    );
}

#[test]
fn a_tiny_removal_still_lays_its_chips() {
    // A 1 J blow removes 6.4e-8 m3 (5.1e-5 kg): below the 1e-4 kg chip threshold no chips were
    // laid, so mass left the world. Any removal lays its chips (LAWS 3), to 1e-9 kg.
    let (mut w, ada, id) = board();
    super::tools_items_tests3::blade_upright(&mut w, ada);
    let (at, way) = mid_face(&w, id);
    let chips0 = laid_bulk(&w);
    let removed = blow(&mut w, ada, id, 1.0, at, way).expect("a blow");
    assert!(removed > 0.0, "the 1 J blow removed nothing");
    assert!(
        removed * 800.0 < 1e-4,
        "premise: {removed} m3 is {} kg, not under the old threshold",
        removed * 800.0
    );
    let chips = laid_bulk(&w) - chips0;
    assert!(
        (chips - removed * 800.0).abs() <= 1e-9,
        "chips {chips} kg vs removed {} kg",
        removed * 800.0
    );
}

#[test]
fn a_built_part_solid_is_born_with_its_rows_water() {
    // FIX FIRST round 2 item 4, through the production births (make_built ->
    // born_part_solid, then rebuild_part_solids): spruce_green's row states
    // born moisture 1.15 kg/kg dry at ambient temperature. (Placed here, not
    // in building_cut_tests.rs, which is at the 400-line limit.)
    let (mut w, _ada, id) = board();
    let born = w.building.part_solids[&id][0].solid.heat;
    assert!(
        (born.moisture_dry - 1.15).abs() < 1e-12
            && born.charred == 0.0
            && (born.surface_k - 293.15).abs() < 1e-9
            && (born.core_k - 293.15).abs() < 1e-9,
        "born heat {born:?}"
    );
    w.building.part_solids.remove(&id);
    w.rebuild_part_solids(id);
    let rebuilt = w.building.part_solids[&id][0].solid.heat;
    assert!(
        (rebuilt.moisture_dry - 1.15).abs() < 1e-12 && rebuilt.charred == 0.0,
        "rebuilt heat {rebuilt:?}"
    );
}
