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
    // the G3 hand-work rows append after them (21 rows in all).
    assert_eq!(names[..4], ["pickaxe", "shovel", "axe", "bow_saw"]);
    assert_eq!(names.len(), 21, "{names:?}");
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
        tip: -1.0,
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
    // face at its tip diameter, an axe's wedge edge, a saw's teeth.
    for tool in &tools {
        let head = head_of(tool);
        let stated = match (tool.edge, tool.teeth, tool.auger) {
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
                        Some(crate::items::WorkingEnd::Point { tip }) if (tip - tool.tip).abs() < 1e-12
                    )
                    && matches!(
                        head.form,
                        crate::items::Form::Block { size } if (size.z - 2.0 * tool.tip).abs() < 1e-12
                    )
            }
            _ => false,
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
