//! Cutting built members on their part solids (W3-10, ADR-0046 addendum): a virgin part solid slices to its analytic section, a notch deepens in the solid (seen by raycast) with its mass
//! conserved into chips, the element severs when the ligament is spent, a notched section fails
//! by utilisation where its virgin twin holds, and a notched member saves and loads with its notch.

use super::building_tests::{centre, wait};
use super::tests::world;
use super::*;
use creeer_materials::MaterialTable;
use creeer_math::glam::{DVec2, DVec3};
use creeer_sim::heat_state::{SolidHeat, enthalpy_joules};
use creeer_sim::items::{Form, Item, Piece};

/// A 150x50 mm spruce board, 2 m long, made a built member where it lies.
pub(super) fn board() -> (ServerWorld, EntityId, EntityId) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    super::tools_items_tests::steel_axe(&mut w, ada);
    let me = centre(&w, ada);
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let ground = w.ground_under(me + east * 1.2);
    let id = w.add_item(
        Item::Piece(
            Piece::solid(
                "spruce_green",
                800.0,
                Form::Block {
                    size: DVec3::new(2.0, 0.15, 0.05),
                },
            ),
            Vec::new(),
        ),
        ground + up * 0.03,
        true,
    );
    w.make_built(id).expect("a member");
    // Until it lies still (dropped on a bank it rocks for a second, by a degree: ADR-0131).
    wait(&mut w, ada, 90);
    (w, ada, id)
}

/// One fixed 100 J blow of the locked steel axe on the board's mid-span thin face (its depth side), straight in. Its volume (m³).
fn axe_blow(w: &mut ServerWorld, ada: EntityId, id: EntityId) -> Option<f64> {
    // GS-3 staging: haft across the board's grain, steered through the hands — the pose the deleted flag's across-grain edge played from.
    let axis = {
        let s = &w.world.bodies[w.index(id).unwrap()].structure;
        let e = (0..s.element_count())
            .find_map(|e| s.member(e))
            .expect("a member");
        (s.position[e.1] - s.position[e.0]).normalize()
    };
    let up = w.world.bodies[w.index(ada).unwrap()].structure.position[0].normalize();
    super::tools_items_tests3::steer_haft_along(w, ada, axis.cross(up));
    let locked = w.lock_head(ada).expect("the axe head");
    let (at, way) = mid_face(w, id);
    // GS-5: through the one handler (100 J staging unchanged).
    w.work_entity(Some(ada), id, (at, way), (100.0, 10.0, &locked))
        .map(|d| d.removed_m3)
}

/// The surface point and inward way at the board's mid-span, on its thin (depth) face: from the element chain and its section frame as they lie.
pub(super) fn mid_face(w: &ServerWorld, id: EntityId) -> (DVec3, DVec3) {
    let i = w.index(id).expect("built");
    let s = &w.world.bodies[i].structure;
    let elements: Vec<usize> = (0..s.element_count())
        .filter(|&e| s.member(e).is_some())
        .collect();
    let chain = super::building_cut::part_chain(s, &elements);
    let total = chain.last().map_or(0.0, |l| l.s1);
    let mid = 0.5 * total;
    let link = chain
        .iter()
        .find(|l| mid >= l.s0 && mid <= l.s1)
        .or_else(|| chain.last())
        .expect("a chain");
    let frame = s.member_frame(link.e).expect("a member frame");
    let t = if link.s1 > link.s0 {
        ((mid - link.s0) / (link.s1 - link.s0)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let on_axis = s.position[link.a] + (s.position[link.b] - s.position[link.a]) * t;
    (on_axis + frame.z * frame.half[1], -frame.z)
}

/// The mid element of `id` now (its chain's middle link).
pub(super) fn mid_element(w: &ServerWorld, id: EntityId) -> usize {
    let i = w.index(id).expect("built");
    let s = &w.world.bodies[i].structure;
    let elements: Vec<usize> = (0..s.element_count())
        .filter(|&e| s.member(e).is_some())
        .collect();
    let chain = super::building_cut::part_chain(s, &elements);
    let total = chain.last().map_or(0.0, |l| l.s1);
    let mid = 0.5 * total;
    chain
        .iter()
        .find(|l| mid >= l.s0 && mid <= l.s1)
        .or_else(|| chain.last())
        .expect("a chain")
        .e
}

/// Bulk mass laid in the world (kg): what the chips a blow laid weigh.
pub(super) fn laid_bulk(w: &ServerWorld) -> f64 {
    w.items
        .laid
        .values()
        .map(|(item, _, _)| match item {
            Item::Bulk(b) => b.mass,
            _ => 0.0,
        })
        .sum()
}

/// Total volume (m³) of `id`'s part solids (one part before a sever, its
/// two sub-parts after: the partition conserves cells).
pub(super) fn total_volume(w: &ServerWorld, id: EntityId) -> f64 {
    w.building
        .part_solids
        .get(&id)
        .map_or(0.0, |ps| ps.iter().map(|p| p.solid.volume()).sum())
}

/// The notch depth (m) seen by raycasting the part solid squarely at its
/// mid-station from the struck face: what the player sees deepening.
fn notch_depth(w: &ServerWorld, id: EntityId) -> f64 {
    let e = mid_element(w, id);
    let part = w
        .building
        .part_solids
        .get(&id)
        .and_then(|ps| ps.iter().find(|p| p.elements.contains(&e)))
        .expect("its part solid");
    let z = part.origin_z + 0.5 * part.length;
    part.solid
        .raycast(DVec3::new(0.0, 0.2, z), DVec3::new(0.0, -1.0, 0.0), 1.0)
        .map_or(0.05, |hit| (0.025 - hit.point.y).max(0.0))
}

#[test]
fn an_axe_cuts_a_built_board_through_by_geometry() {
    // Baseline (step 0, the deleted counter): at this same fixed 100 J
    // steel-axe blow the volume counter severed a 50 mm-thick member in 2
    // blows (chopped 2.77e-5 m³/blow against notch_volume(25 mm, 50 mm)
    // = 4.91e-5 m³), wherever the volume went. Geometry severs when the
    // wedge reaches through the 50 mm depth across the 150 mm width:
    // measured 5 blows (removed 6.4/19/32/44/56e-6 m³, the wedge prism 1/2*span*depth^2*tan(half-angle)
    // per blow as it deepens). The numbers differ because the ligament argument differs, not a tuning.
    let (mut w, ada, id) = board();
    let virgin_vol = total_volume(&w, id);
    let mut depth = 0.0;
    let mut blows = 0u32;
    loop {
        blows += 1;
        let vol0 = total_volume(&w, id);
        let chips0 = laid_bulk(&w);
        let removed = axe_blow(&mut w, ada, id).expect("a blow on the board");
        assert!(removed > 0.0, "blow {blows} removed nothing");
        // Mass ledger (LAWS 3): the chips laid weigh what the solid lost.
        let chips = laid_bulk(&w) - chips0;
        assert!(
            (chips - removed * 800.0).abs() <= 1e-9,
            "blow {blows}: chips {chips} kg vs removed {} kg",
            removed * 800.0
        );
        assert!(
            ((vol0 - total_volume(&w, id)) - removed).abs() <= 1e-9,
            "blow {blows}: solid lost {} m3, blow reported {removed}",
            vol0 - total_volume(&w, id)
        );
        if w.take_notes().iter().any(|(_, n)| n == "cut through") {
            break;
        }
        let seen = notch_depth(&w, id);
        assert!(
            seen > depth,
            "blow {blows}: notch seen at {seen} m, was {depth}"
        );
        depth = seen;
        assert!(blows < 20, "never severed (depth {depth})");
        wait(&mut w, ada, 2);
    }
    assert_eq!(
        blows, 5,
        "100 J steel axe through 50 mm of spruce: {depth} m seen"
    );
    assert!(depth > 0.04, "severed with only {depth} m of notch seen");
    // The severed pieces come apart as their own entities (salvage: the
    // first keeps the board's item, each element keeps its wood, each
    // piece keeps its part solid), and solid + chips weigh the board.
    wait(&mut w, ada, 90);
    let pieces: Vec<EntityId> = w
        .building
        .built
        .keys()
        .copied()
        .filter(|b| *b == id || w.building.part_solids.contains_key(b))
        .collect();
    assert!(pieces.len() >= 2, "the cut board is pieces now: {pieces:?}");
    let first = &w.building.built[&id];
    assert_eq!(first.items.len(), 1, "the first piece keeps the board item");
    for piece in &pieces {
        let rec = &w.building.built[piece];
        assert!(
            rec.woods
                .iter()
                .all(|wood| wood.as_deref() == Some("spruce_green")),
            "piece {piece:?} woods {rec:?}"
        );
        assert!(
            w.building.part_solids.contains_key(piece),
            "piece {piece:?} has no part solid"
        );
    }
    let solid_vol: f64 = pieces.iter().map(|b| total_volume(&w, *b)).sum();
    let dust = 4.0 * creeer_sim::solid::ops::SLIVER_VOL;
    assert!(
        ((virgin_vol - solid_vol) - laid_bulk(&w) / 800.0).abs() <= dust,
        "board {} m3, pieces {solid_vol}, chips {} kg",
        virgin_vol,
        laid_bulk(&w)
    );
}

#[test]
fn a_notched_board_fails_by_utilisation_where_its_twin_holds() {
    // The proof load (ADR-0047 plastic block on the sliced section):
    // 10 kN acting 20 mm toward the struck face from the centroid, spruce
    // green's tension (61 MPa) and compression (18.8 MPa) strengths from
    // its law. Virgin section utilisation 0.08 (holds); the same section
    // after 4 of its 5 severing blows (area 19% left) is at 6.0 (fails).
    let law = creeer_materials::MaterialTable::reference();
    let spruce = law.get("spruce_green").expect("shipped");
    let (f_t, f_c) = (spruce.law.f_t_par, spruce.law.f_c_par);
    let slice_at_mid = |w: &ServerWorld, id: EntityId| {
        let e = mid_element(w, id);
        let part = w
            .building
            .part_solids
            .get(&id)
            .and_then(|ps| ps.iter().find(|p| p.elements.contains(&e)))
            .expect("its part solid");
        part.solid
            .slice_section(
                DVec3::new(0.0, 0.0, part.origin_z + 0.5 * part.length),
                DVec3::Z,
            )
            .expect("a section")
    };
    let (twin_w, _, twin) = board();
    let virgin = slice_at_mid(&twin_w, twin);
    let load = DVec2::new(0.0, 0.02);
    let held = virgin.utilisation(10_000.0, load, f_t, f_c);
    assert!(held < 1.0, "the twin should hold: {held}");
    let (mut w, ada, id) = board();
    for _ in 0..4 {
        axe_blow(&mut w, ada, id).expect("a blow");
        wait(&mut w, ada, 2);
    }
    w.take_notes();
    let notched = slice_at_mid(&w, id);
    assert!(
        notched.area < 0.25 * virgin.area,
        "notched {} vs virgin {}",
        notched.area,
        virgin.area
    );
    let failed = notched.utilisation(10_000.0, load, f_t, f_c);
    assert!(failed >= 1.0, "the notched section should fail: {failed}");
    // And its FEA section in the structure shrank with the slice.
    let i = w.index(id).expect("built");
    let shrunk = (0..w.world.bodies[i].structure.element_count())
        .filter_map(|e| w.world.bodies[i].structure.section_of(e))
        .map(|sec| sec.area)
        .fold(f64::INFINITY, f64::min);
    assert!(
        shrunk < 0.5 * virgin.area,
        "smallest element section {shrunk} vs virgin {}",
        virgin.area
    );
}

#[test]
fn a_notched_board_saves_and_loads_with_its_notch() {
    let (mut w, ada, id) = board();
    for _ in 0..2 {
        axe_blow(&mut w, ada, id).expect("a blow");
        wait(&mut w, ada, 2);
    }
    let before_vol = total_volume(&w, id);
    let before_depth = notch_depth(&w, id);
    assert!(
        before_depth > 0.01,
        "notched {before_depth} m before saving"
    );
    let bytes = w.to_save().to_bytes();
    let mut loaded = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("the save reads"),
        super::tests::terrain(),
    );
    let ada2 = loaded.avatar_of("ada");
    assert!(
        loaded.building.part_solids.contains_key(&id),
        "the loaded board lost its part solid"
    );
    let after_vol = total_volume(&loaded, id);
    assert!(
        (after_vol / before_vol - 1.0).abs() < 1e-9,
        "volume {before_vol} vs {after_vol}"
    );
    let after_depth = notch_depth(&loaded, id);
    assert!(
        (after_depth - before_depth).abs() < 1e-9,
        "notch {before_depth} vs {after_depth} m"
    );
    // Three more measured blows sever it (5 in all, as uninterrupted).
    super::tools_items_tests::steel_axe(&mut loaded, ada2);
    let mut more = 0u32;
    loop {
        more += 1;
        axe_blow(&mut loaded, ada2, id).expect("a blow");
        if loaded.take_notes().iter().any(|(_, n)| n == "cut through") {
            break;
        }
        assert!(more < 20, "never severed after load");
        wait(&mut loaded, ada2, 2);
    }
    assert_eq!(
        more, 3,
        "2 blows before the save, then {more} more to sever"
    );
}

#[test]
fn a_built_board_is_sawn_through_where_aimed() {
    let (mut w, ada, id) = board();
    let saw = super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Toothed {
            kerf: 0.0015,
            pitch: 0.004,
            length: 0.35,
            tip_radius: 0.001,
        },
        hardness_pa: 6.0e9,
        material: "steel_hardened".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    };
    let mut strokes = 0u32;
    loop {
        strokes += 1;
        let (at, way) = mid_face(&w, id);
        let done = w.work_entity(Some(ada), id, (at, way), (100.0, 10.0, &saw));
        let removed = done.map(|d| d.removed_m3).unwrap_or_else(|| {
            panic!(
                "stroke {strokes} at {at:?} way {way:?} notes {:?}",
                w.take_notes()
            )
        });
        assert!(removed > 0.0, "stroke {strokes} removed nothing");
        if w.take_notes().iter().any(|(_, n)| n == "cut through") {
            break;
        }
        assert!(strokes < 30, "never sawn through");
        wait(&mut w, ada, 2);
    }
    assert!(strokes <= 10, "sawn through in {strokes} strokes");
}

#[test]
fn severing_a_built_part_keeps_its_heat_state() {
    // FIX FIRST round 2 item 1: heat is intensive, so both fragments inherit it.
    let mut heat = SolidHeat::uniform(900.0);
    heat.core_k = 500.0;
    heat.moisture_dry = 0.30;
    heat.charred = 0.20;
    let parent = super::building_cut_review_tests::three_ring_stem(heat);
    let row = MaterialTable::reference()
        .get("spruce_green")
        .unwrap()
        .clone();
    let (mass, energy) = (parent.mass(), enthalpy_joules(&row, parent.mass(), &heat));
    let (left, right) = super::building_cut::split_solid_at(&parent, 0.0).expect("both sides");
    assert_eq!(left.heat, heat, "left fragment keeps the heat state");
    assert_eq!(right.heat, heat, "right fragment keeps the heat state");
    let booked = enthalpy_joules(&row, left.mass(), &left.heat)
        + enthalpy_joules(&row, right.mass(), &right.heat);
    assert!(
        (left.mass() + right.mass() - mass).abs() <= 1e-9 * mass,
        "mass {mass}"
    );
    assert!(
        (booked - energy).abs() <= 1e-9 * energy.abs().max(1.0),
        "enthalpy {energy} -> {booked}"
    );
}
