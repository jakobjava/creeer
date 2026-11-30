use super::*;

/// The bridge site's loads (`data/kit.ron`) drawn as what they are (G2.11 L2): a granite
/// block dressed stone with its crystals, a sack of gravel a sack in its cloth's colour, the
/// load crate its boards, a sleeper a sawn block; none plainly.
#[test]
fn the_loads_are_drawn_as_what_they_are() {
    let data = creeer_data::Data::base();
    let palette = creeer_art::Palette::from_data(&data).expect("the palette");
    let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&data).expect("rocks");
    let materials = creeer_materials::MaterialTable::from_data(&data).expect("materials");
    let mut arena = creeer_render::MeshArena::default();
    let meshes = PartMeshes::register(&mut arena, &palette, &[]).with_matter(&rocks, &materials);
    let colour = |name| rocks.rocks[usize::from(rocks.rock(name).expect(name))].color;
    let timber = (palette.token("timber").and_then(|t| t.shade.fixed()))
        .expect("timber")
        .0;
    let at = (DVec3::ZERO, DQuat::IDENTITY);
    let crate_half = DVec3::new(0.4, 0.25, 0.25);
    let things = [
        block(
            1,
            at,
            DVec3::new(0.16, 0.075, 0.1),
            colour("granite"),
            ((0.0, 0.0), 25.5),
        ),
        block(
            2,
            at,
            DVec3::new(0.225, 0.05, 0.145),
            colour("gravel"),
            ((0.0, 0.0), 25.0),
        ),
        block(3, at, crate_half, timber, ((0.0, 0.0), 18.0)),
        block(
            4,
            at,
            DVec3::new(0.6, 0.05, 0.075),
            timber,
            ((0.0, 0.0), 7.56),
        ),
    ];
    let mut scene = Scene::default();
    let rest = draw(&mut scene, &meshes, DVec3::ZERO, &things);
    assert!(rest.is_empty(), "drawn plainly: {rest:?}");
    let count = |mesh: Option<MeshId>| mesh.map_or(0, |m| scene.instances_of(m).len());
    assert_eq!(count(meshes.block_of(colour("granite"))), 1);
    assert_eq!(
        meshes.dressed.map(|d| d[1]),
        meshes.block_of(colour("granite"))
    );
    let sack = scene.instances_of(meshes.sack.expect("a sack"));
    assert_eq!(sack.len(), 1);
    let cloth = meshes.cloth.map(|c| f32::from(c) / 255.0);
    let tone = sack[0].material.base_color[0] / cloth[0];
    assert!((0.9..=1.1).contains(&tone), "{tone}");
    assert!((0..3).all(|k| (sack[0].material.base_color[k] - cloth[k] * tone).abs() < 1e-6));
    assert!(
        count(meshes.board_of(timber)) > 16,
        "{}",
        count(meshes.board_of(timber))
    );
}

/// Rectangular structure members stay sawn blocks when fastened; round poles stay rods.
#[test]
fn fastened_rectangular_planks_stay_blocks_not_round_logs() {
    let plank = member(
        7,
        0,
        (DVec3::ZERO, DVec3::new(1.2, 0.0, 0.0)),
        0.075,
        Some(([0.075, 0.025], DVec3::Y)),
    )
    .expect("plank");
    assert_eq!(plank.form, Form::Block(DVec3::new(0.6, 0.075, 0.025)));
    assert_eq!(plank.made, Made::Member);
    let pole = member(7, 1, (DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0)), 0.05, None).expect("pole");
    assert_eq!(
        pole.form,
        Form::Rod {
            radius: 0.05,
            length: 2.0,
            taper: 1.0
        }
    );
}

/// A rod's prism is told from a stone's ellipsoid; tones differ from part to part.
#[test]
fn a_rod_s_hull_is_told_by_its_rings() {
    use creeer_math::det::sin_cos;
    let prism: Vec<DVec3> = (0..32)
        .map(|k| {
            let (s, c) = sin_cos(f64::from(k % 16) * std::f64::consts::TAU / 16.0);
            let x = if k < 16 { -0.8 } else { 0.8 };
            DVec3::new(x, 0.05 * c, 0.05 * s)
        })
        .collect();
    let (radius, length) = rod_of(&prism).expect("a rod");
    assert!((radius - 0.05).abs() < 1e-9 && (length - 1.6).abs() < 1e-9);
    let lump: Vec<DVec3> = (0..62)
        .map(|k| {
            let (s, c) = sin_cos(f64::from(k) * 0.7);
            let (s3, _) = sin_cos(f64::from(k) * 0.21);
            DVec3::new(0.1 * c, 0.05 * s, 0.08 * s3)
        })
        .collect();
    assert!(rod_of(&lump).is_none());
    let tones: Vec<f32> = (0..50).map(|k| tone_seed(k).0).collect();
    let mean = tones.iter().sum::<f32>() / 50.0;
    assert!((0.35..0.65).contains(&mean), "{mean}");
    assert!(tones.iter().all(|t| (0.0..=1.0).contains(t)));
    assert_ne!(tone_seed(1), tone_seed(2));
}
