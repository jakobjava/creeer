use super::*;

fn spruce_log() -> Stock {
    let (length, radius, density) = (2.0, 0.14, 550.0);
    let mass = density * std::f64::consts::PI * radius * radius * length;
    Stock::Log {
        length,
        radius,
        mass,
        material: "spruce_green".into(),
        density,
    }
}

#[test]
fn base_woodworking_ron_loads_and_conserves_mass_across_every_op_and_tier() {
    let cfg = Woodworking::from_data(&Data::base()).expect("woodworking.ron loads");
    let log = spruce_log();
    for op in [
        Operation::Rive,
        Operation::Hew,
        Operation::Shave,
        Operation::Slab,
    ] {
        for tier in [
            ToolTier::Stone,
            ToolTier::MetalAxe,
            ToolTier::MetalSaw,
            ToolTier::PoweredSaw,
        ] {
            let out = cfg.breakdown(&log, op, tier).expect("breakdown ok");
            assert!(!out.pieces.is_empty(), "{op:?}/{tier:?} produced nothing");
            let total = out.pieces.iter().map(Piece::mass).sum::<f64>()
                + out.chips.as_ref().map_or(0.0, |c| c.mass);
            assert!(
                (total - log.mass()).abs() < 1e-6,
                "{op:?}/{tier:?}: mass drift {} kg",
                total - log.mass()
            );
        }
    }
}

#[test]
fn tool_progression_improves_speed_and_yield_from_stone_to_saw() {
    let cfg = Woodworking::from_data(&Data::base()).expect("woodworking.ron loads");
    let log = spruce_log();
    let stone = cfg
        .breakdown(&log, Operation::Rive, ToolTier::Stone)
        .unwrap();
    let axe = cfg
        .breakdown(&log, Operation::Rive, ToolTier::MetalAxe)
        .unwrap();
    let saw = cfg
        .breakdown(&log, Operation::Rive, ToolTier::MetalSaw)
        .unwrap();
    assert!(saw.work_joules < axe.work_joules && axe.work_joules < stone.work_joules);
    let mass = |b: &Breakdown| b.pieces.iter().map(Piece::mass).sum::<f64>();
    assert!(
        mass(&saw) > mass(&stone),
        "saw yields more lumber than stone"
    );
    assert!(saw.pieces.len() >= stone.pieces.len());
}

#[test]
fn birch_is_harder_to_rive_than_spruce() {
    let cfg = Woodworking::from_data(&Data::base()).expect("woodworking.ron loads");
    let spruce = spruce_log();
    let birch = Stock::Log {
        length: 2.0,
        radius: 0.14,
        mass: spruce.mass(),
        material: "birch_green".into(),
        density: 650.0,
    };
    let w_s = cfg
        .work_required(&spruce, Operation::Rive, ToolTier::Stone)
        .unwrap();
    let w_b = cfg
        .work_required(&birch, Operation::Rive, ToolTier::Stone)
        .unwrap();
    assert!(w_b > w_s * 1.3, "birch {w_b} vs spruce {w_s}");
}
