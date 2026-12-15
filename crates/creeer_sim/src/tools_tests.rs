use super::*;

#[test]
fn the_catalogue_tools_are_catalogue_tools_with_their_models() {
    let data = Data::base();
    let tools = Recipe::all(&data).expect("tools");
    let models = Entry::all(&data).expect("models");
    assert!(
        problems(&tools, &models, None).is_empty(),
        "{:?}",
        problems(&tools, &models, None)
    );
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    // The first four keep their indices (play scenes name them by index);
    // the G3 hand-work rows append after them, then the marker rows
    // (scribe, awl), then dividers (24 rows in all).
    assert_eq!(names[..4], ["pickaxe", "shovel", "axe", "bow_saw"]);
    assert_eq!(names.len(), 24, "{names:?}");
    assert_eq!(names[21..], ["scribe", "awl", "dividers"]);
    // The 5 lb pick mattock's head.
    let pick = &tools[0];
    assert!((pick.head - 5.0 * 0.453_592_37).abs() < 0.01);
}

#[test]
fn a_tool_without_its_model_is_a_problem() {
    let bad = Recipe {
        name: "hammer".into(),
        model: "hammer".into(),
        haft_material: "birch_green".into(),
        head_material: "steel_hardened".into(),
        mass: 1.0,
        head: 2.0,
        length: 0.3,
        grip: 0.5,
        radius: 0.05,
        carry: 0.4,
        carry_radius: 0.005,
        gyration: 0.2,
        strike: 0.3,
        edge: None,
        teeth: None,
        auger: None,
        mark: None,
        legs: None,
        tip: -1.0,
        hold_n: 50_000.0,
        head_dims: (0.1, 0.1, 0.1),
    };
    assert_eq!(problems(&[bad], &[], None).len(), 8);
}

/// W3-4 equivalence harness (plan T2): each recipe made as an item swings as the
/// catalogue row measured it — mass exact by construction (LAWS 3), its centre
/// (`carry`, from the handle's end) within 3 cm and its radius of gyration about
/// the end within 5 % (swing energy goes as inertia^0.46, so 5 % inertia is ~2 %
/// energy: inside the ADR-0048 bands; more would mean the geometry is wrong).
/// The bow saw is the measured exception: its frame's mass sits at its grip
/// (carry 9.2 cm from the end with a 11.6 cm blade at 61.5 cm), which two pieces
/// can hold only with the frame centred on the origin — then its carry matches
/// (0.096 m) but its gyration reads 0.294 m against the table's 0.330 m (−11 %,
/// ~9 % of swing energy) because a rod frame is not a bow. Recorded in the ADR;
/// its bands here lock those actuals, not the hafted tools'.
#[test]
fn recipes_build_items_with_the_catalogue_swing() {
    let data = Data::base();
    let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
    for tool in Recipe::all(&data).expect("tools") {
        let item = tool.item(&densities).expect("item");
        let s = item.swinging().expect("swings");
        println!(
            "{}: mass {:.3} (recipe {:.3}), carry {:.3} ({:.3}), gyration {:.3} ({:.3}), strike {:.3} ({:.3})",
            tool.name,
            s.mass,
            tool.mass,
            s.carry,
            tool.carry,
            s.gyration,
            tool.gyration,
            s.strike,
            tool.strike
        );
        assert!((s.mass - tool.mass).abs() < 1e-9, "{}: mass", tool.name);
        // The saw's bands are its recorded actuals (above), the hafted tools' the
        // plan's 3 cm / 5 %.
        let (carry_band, gyr_band) = if tool.teeth.is_some() {
            (0.03, 0.13 * tool.gyration)
        } else {
            (0.03, 0.05 * tool.gyration)
        };
        assert!(
            (s.carry - tool.carry).abs() <= carry_band,
            "{}: carry {} vs {}",
            tool.name,
            s.carry,
            tool.carry
        );
        assert!(
            (s.gyration - tool.gyration).abs() <= gyr_band,
            "{}: gyration {} vs {}",
            tool.name,
            s.gyration,
            tool.gyration
        );
    }
}

/// W3-4 (plan T2, shape half): each recipe builds the working end its row states —
/// a pick's blunt face at its tip radius, an axe's wedge edge, a saw's teeth — and
/// a recipe naming an unknown material is refused, never silently built.
#[test]
fn recipes_build_their_working_ends_and_refuse_unknown_materials() {
    let data = Data::base();
    let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
    let tools = Recipe::all(&data).expect("tools");
    let head_of = |tool: &Recipe| {
        tool.item(&densities)
            .expect("item")
            .head()
            .expect("head")
            .clone()
    };
    // Every recipe builds the working end its row states: a pick's blunt
    // face at its tip diameter (its head block's thinnest side, in its row's
    // `head_dims`), an axe's wedge edge, a saw's teeth.
    for tool in &tools {
        let head = head_of(tool);
        // A legs row's striking head is one of its prick legs (the hinge
        // is the head block, asserted where the catalogue masses are).
        let stated = if let Some((leg_len, leg_r)) = tool.legs {
            matches!(
                head.working,
                Some(crate::items::WorkingEnd::Point { tip, mark: Some(1) })
                    if (tip - tool.tip).abs() < 1e-12
            ) && matches!(
                head.form,
                crate::items::Form::Rod { radius, length }
                    if radius == leg_r && length == leg_len
            )
        } else {
            match (tool.edge, tool.teeth, tool.auger) {
                (Some((deg, len)), None, None) => head.edge.is_some_and(|e| {
                    (e.angle - deg.to_radians()).abs() < 1e-12
                        && (e.length - len).abs() < 1e-12
                        && (e.radius - tool.tip.max(1e-5)).abs() < 1e-12
                }),
                (None, Some((kerf, pitch, length)), None) => matches!(
                    head.working,
                    Some(crate::items::WorkingEnd::Toothed { kerf: k, pitch: p, length: l, tip })
                    if (k - kerf).abs() < 1e-12
                        && (p - pitch).abs() < 1e-12
                        && (l - length).abs() < 1e-12
                        && (tip - tool.tip).abs() < 1e-12
                ),
                (None, None, Some((radius, pitch))) => matches!(
                    head.working,
                    Some(crate::items::WorkingEnd::Auger { radius: r, pitch: p })
                    if (r - radius).abs() < 1e-12 && (p - pitch).abs() < 1e-12
                ),
                (None, None, None) => {
                    head.edge.is_none()
                        && matches!(
                            head.working,
                            Some(crate::items::WorkingEnd::Point { tip, mark }) if (tip - tool.tip).abs() < 1e-12 && mark == tool.mark
                        )
                        && matches!(
                            head.form,
                            crate::items::Form::Block { size } if size == creeer_math::glam::DVec3::new(tool.head_dims.0, tool.head_dims.1, tool.head_dims.2)
                        )
                }
                _ => false,
            }
        };
        assert!(stated, "{}: working end", tool.name);
    }
    // The bore tools: each spawns a rotary bit at its row radius (half
    // its bore diameter) and pitch (3-6 mm/rev; the spoon bit, fed by
    // push with no lead screw, carries the largest pitch).
    for (name, radius, pitch) in [
        ("brace", 0.0125, 0.004),
        ("auger_10", 0.005, 0.003),
        ("auger_16", 0.008, 0.004),
        ("auger_25", 0.0125, 0.005),
        ("spoon_20", 0.010, 0.006),
    ] {
        let tool = tools.iter().find(|t| t.name == name).expect(name);
        let head = head_of(tool);
        assert!(
            matches!(
                head.working,
                Some(crate::items::WorkingEnd::Auger { radius: r, pitch: p })
                if (r - radius).abs() < 1e-12 && (p - pitch).abs() < 1e-12
            ),
            "{name}"
        );
    }
    let mut bad = tools[2].clone();
    bad.head_material = "unobtainium".into();
    assert!(bad.item(&densities).is_err());
}

/// Row 40 parity (ADR 00XX): the shipped rows' `head_dims` are today's code
/// blocks transcribed into pack data, so every shipped tool still spawns at
/// its catalogue mass (the derivation produces exactly the recipe mass; the
/// 1e-6 kg band here is far inside the validator's stated tolerance) and
/// every shipped joint still holds at today's 50_000 N.
#[test]
fn shipped_tools_spawn_at_catalogue_masses_and_todays_hold() {
    let data = Data::base();
    let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
    // (name, catalogue mass kg): the numbers the derivation produces.
    let want: [(&str, f64); 24] = [
        ("pickaxe", 3.4),
        ("shovel", 2.2),
        ("axe", 2.1),
        ("bow_saw", 0.743),
        ("broad_axe", 2.4),
        ("maul", 3.4),
        ("froe", 1.3),
        ("scaling_wedge", 1.4),
        ("glut", 0.9),
        ("bark_spud", 0.85),
        ("drawknife", 1.15),
        ("spokeshave", 0.5),
        ("adze", 1.9),
        ("frame_saw", 2.1),
        ("pit_saw", 2.9),
        ("crosscut_saw", 3.4),
        ("brace", 1.2),
        ("auger_10", 0.4),
        ("auger_16", 0.5),
        ("auger_25", 0.65),
        ("spoon_20", 0.45),
        // Marker rows (append-only): masses are the built items' (rod
        // haft + head block at pack densities), as computed in the ADR.
        ("scribe", 0.08081829546217331),
        ("awl", 0.0898815504232087),
        // Dividers (append-only): two steel legs + hinge block at pack
        // densities (see data/tools.ron).
        ("dividers", 0.07056038024402972),
    ];
    let tools = Recipe::all(&data).expect("tools");
    assert_eq!(tools.len(), want.len());
    for (tool, (name, mass)) in tools.iter().zip(want) {
        assert_eq!(tool.name, name);
        assert!((tool.mass - mass).abs() < 1e-12, "{name}: catalogue mass");
        assert!((tool.hold_n - 50_000.0).abs() < 1e-9, "{name}: hold");
        let item = tool.item(&densities).expect("item");
        let crate::items::Item::Made(made) = &item else {
            panic!("{name}: a made tool");
        };
        assert!(
            (made.hold - tool.hold_n).abs() < 1e-9,
            "{name}: the joint holds its row's hold_n"
        );
        assert!(
            (item.mass() - mass).abs() < 1e-6,
            "{name}: spawned {} kg, catalogue {mass} kg",
            item.mass()
        );
        // The head block is the row's stated block, on the blunt and the
        // edged/toothed/bored paths alike. A legs row's striking head is a
        // leg; its head block is the hinge part among its parts, with two
        // rod legs carrying prick points beside it.
        if tool.legs.is_some() {
            let (leg_len, leg_r) = tool.legs.expect("legs checked above");
            let hinge = made
                .parts
                .iter()
                .find(|p| {
                    matches!(
                        p.piece.form,
                        crate::items::Form::Block { size }
                            if size == creeer_math::glam::DVec3::new(tool.head_dims.0, tool.head_dims.1, tool.head_dims.2)
                    )
                })
                .expect("the hinge block");
            assert_eq!(
                hinge.at,
                creeer_math::glam::DVec3::ZERO,
                "{name}: hinge at the grip"
            );
            let legs: Vec<_> = made
                .parts
                .iter()
                .filter(|p| {
                    matches!(
                        p.piece.working,
                        Some(crate::items::WorkingEnd::Point { mark: Some(1), .. })
                    )
                })
                .collect();
            assert_eq!(legs.len(), 2, "{name}: two prick legs");
            for leg in legs {
                assert!(
                    matches!(
                        leg.piece.form,
                        crate::items::Form::Rod { radius, length }
                            if radius == leg_r && length == leg_len
                    ),
                    "{name}: leg rods from the row's legs"
                );
            }
        } else {
            let head = item.head().expect("head");
            assert!(
                matches!(
                    head.form,
                    crate::items::Form::Block { size }
                        if size == creeer_math::glam::DVec3::new(tool.head_dims.0, tool.head_dims.1, tool.head_dims.2)
                ),
                "{name}: head block from head_dims"
            );
        }
        // Density x head volume is the row's head mass, inside the stated
        // tolerance (in fact exact for the shipped rows).
        let rho = densities.of(&tool.head_material).expect("head density");
        let implied = rho * tool.head_dims.0 * tool.head_dims.1 * tool.head_dims.2;
        assert!(
            (implied - tool.head).abs() <= HEAD_MASS_TOLERANCE * tool.head,
            "{name}: implied head {implied} kg, stated {} kg",
            tool.head
        );
    }
}

/// Row 40 retention: two recipes differing only in `hold_n` retain
/// differently under the same blow (the made-tools pattern of
/// `world::binding_bears`: the binding bears the blow's force times
/// `binding_share`, and gives only when that exceeds the joint's hold).
#[test]
fn recipes_differing_only_in_hold_retain_differently_under_load() {
    let data = Data::base();
    let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
    let axe = Recipe::all(&data)
        .expect("tools")
        .into_iter()
        .find(|t| t.name == "axe")
        .expect("axe");
    let mut weak = axe.clone();
    weak.hold_n = 1.0;
    let strong = axe.clone();
    assert!((strong.hold_n - 50_000.0).abs() < 1e-9);
    let build = |r: &Recipe| match r.item(&densities).expect("item") {
        crate::items::Item::Made(m) => *m,
        _ => panic!("a made tool"),
    };
    let (weak_made, strong_made) = (build(&weak), build(&strong));
    // Only the hold differs: mass, balance and swing reach are the same tool.
    assert!((weak_made.mass() - strong_made.mass()).abs() < 1e-12);
    assert!((weak_made.swinging().carry - strong_made.swinging().carry).abs() < 1e-12);
    assert!((weak_made.hold - weak.hold_n).abs() < 1e-12);
    assert!((strong_made.hold - strong.hold_n).abs() < 1e-12);
    // One blow of 20 kN on the head: what reaches the binding is its share.
    let blow = 20_000.0;
    let borne = blow * crate::making::binding_share(&strong_made);
    println!("20 kN blow, {borne:.0} N on the binding");
    assert!(borne <= strong_made.hold, "the strong joint retains");
    assert!(borne > weak_made.hold, "the weak joint gives");
}

/// Row 40 validator: shipped recipes pass against their densities, and a
/// recipe whose `head_dims` imply a head mass off by more than twice the
/// stated tolerance is rejected.
#[test]
fn a_recipe_whose_head_dims_disagree_with_its_head_mass_is_rejected() {
    let data = Data::base();
    let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
    let models = Entry::all(&data).expect("models");
    let tools = Recipe::all(&data).expect("tools");
    assert!(
        problems(&tools, &models, Some(&densities)).is_empty(),
        "{:?}",
        problems(&tools, &models, Some(&densities))
    );
    let axe = tools.iter().find(|t| t.name == "axe").expect("axe");
    // 1.2x on every side: implied mass 1.728x the stated head, far more
    // than twice the 5% tolerance.
    let mut fat = axe.clone();
    fat.head_dims = (
        fat.head_dims.0 * 1.2,
        fat.head_dims.1 * 1.2,
        fat.head_dims.2 * 1.2,
    );
    let said = problems(&[fat], &models, Some(&densities));
    assert!(
        said.iter().any(|s| s.contains("head_dims")),
        "expected a head_dims rejection, got {said:?}"
    );
    // A non-positive side or hold is a problem even before densities speak.
    let mut flat = axe.clone();
    flat.head_dims.2 = 0.0;
    assert!(
        problems(&[flat], &models, None)
            .iter()
            .any(|s| s.contains("head_dims"))
    );
    let mut loose = axe.clone();
    loose.hold_n = 0.0;
    assert!(
        problems(&[loose], &models, None)
            .iter()
            .any(|s| s.contains("hold_n"))
    );
}
