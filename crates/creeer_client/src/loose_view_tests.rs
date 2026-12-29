use super::*;

#[test]
fn a_point_on_a_loose_thing_names_its_matter() {
    let data = crate::content::data();
    let terrain =
        creeer_server::world::load_terrain(&data, crate::planet_net::PLANET).expect("terrain");
    let mut view = LooseView::new(&terrain).expect("scatter");
    let spawn = creeer_server::world::spawn_point(&terrain);
    view.update(&terrain, spawn, (0, 0));
    let rocks = &terrain.planet().geology.rocks;
    let taken = BTreeSet::new();
    let laid = BTreeMap::new();
    let thing = view
        .things(&taken, &laid, rocks)
        .into_iter()
        .next()
        .expect("something lying about");
    let member = view
        .member_at(thing.centre, &taken, &laid, rocks)
        .expect("the thing at its centre");
    assert!(!member.material.is_empty(), "its matter named: {member:?}");
    assert!(member.radius > 0.0, "its radius: {}", member.radius);
    assert!(
        member.a.distance(thing.centre) < 0.6 && member.b.distance(thing.centre) < 0.6,
        "about its centre {}: {member:?}",
        thing.word
    );
    assert!(
        view.member_at(thing.centre + DVec3::X * 50.0, &taken, &laid, rocks)
            .is_none(),
        "nothing there"
    );
    // A laid thing sounds on its material (its rock), not its word ("stone" rings
    // on no matter in the library): the member names the granite it is.
    let mut laid = BTreeMap::new();
    laid.insert(
        (1 << 63) | 7,
        Laid {
            id: (1 << 63) | 7,
            centre: thing.centre + DVec3::X * 5.0,
            turn: thing.turn,
            half: thing.half,
            colour: [128, 120, 110],
            word: "stone".into(),
            material: "granite".into(),
            parts: Vec::new(),
            mass: 1.0,
            grip: None,
        },
    );
    let member = view
        .member_at(thing.centre + DVec3::X * 5.0, &taken, &laid, rocks)
        .expect("the laid stone at its centre");
    assert_eq!(member.material, "granite", "its matter, not its word");
}
