//! Pins `solid_view`'s bark to the uncut trunk's look (`solid_meshes.rs`): spoken for
//! here are the species' bark token and marks, the tree's own tone, smooth (averaged)
//! bark normals, the canonical grain-up frame, fresh-wood cut faces, and colours carried
//! in sRGB exactly once.

use super::*;
use crate::solid_meshes::{ao_height, linear_srgb, solid_to_meshes, trunk_height_mode};
use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_render::{Grain, Material};
use creeer_sim::solid::{SolidBase, SolidBody, StemRing};
use creeer_sim::trees::Standing;
use creeer_sim::trees::spine;

pub(super) fn stem(material: &str) -> SolidBody {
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

pub(super) fn standing(species: u16, seed: u64) -> Standing {
    Standing {
        id: 7,
        base: DVec3::ZERO,
        turn: DQuat::IDENTITY,
        species,
        seed,
        dbh: 0.3,
    }
}

pub(super) fn species() -> Vec<creeer_sim::trees::Species> {
    creeer_sim::trees::species::load(&creeer_data::Data::base()).expect("the species")
}

/// The solid bark names the very palette token (and marks) the uncut tree mesh names, in
/// the tree-bark grain, for every species; its cut faces are round-grain `wood_cut` parts,
/// as a log's ends are.
#[test]
#[allow(clippy::cast_possible_truncation)]
fn bark_names_the_species_token_and_cut_faces_are_log_ends() {
    let palette = creeer_art::Palette::from_data(&creeer_data::Data::base()).expect("palette");
    let token = |name: &str| u16::try_from(palette.index(name).expect(name)).expect("few tokens");
    for (i, sp) in species().iter().enumerate() {
        let (bark, cut, _, _) = {
            let solid = stem(&sp.wood);
            let paint = standing_paint(sp, &standing(i as u16, 12345), &solid);
            solid_to_meshes(&solid, &paint)
        };
        assert!(!bark.indices.is_empty(), "{}: no bark", sp.name);
        // The species' bark colour is its token's colour (the shader's): one source.
        assert_eq!(
            palette
                .token(&sp.tokens.bark)
                .and_then(|t| t.shade.fixed())
                .map(|c| c.0),
            Some(sp.bark),
            "{}",
            sp.name
        );
        for v in &bark.vertices {
            assert_eq!(
                v.material & 0xffff,
                u32::from(token(&sp.tokens.bark)),
                "{}: bark token",
                sp.name
            );
            assert_eq!(
                (v.detail >> 8) & 0xff,
                Grain::TreeBark as u32,
                "{}: tree-bark grain (micro-bump, collar)",
                sp.name
            );
            match &sp.tokens.marks {
                Some(marks) => assert!(
                    (v.grain[0] - f32::from(token(marks))).abs() < 1e-6,
                    "{}: marks token",
                    sp.name
                ),
                None => assert!(v.grain[0] < 0.0, "{}: no marks", sp.name),
            }
        }
        assert!(!cut.indices.is_empty(), "{}: no cut faces", sp.name);
        for v in &cut.vertices {
            assert!(v.is_part(), "{}: a cut face is a part", sp.name);
            assert_eq!(
                v.material & 0x7fff,
                u32::from(token(crate::solid_meshes::CUT_TOKEN)),
                "{}: wood_cut",
                sp.name
            );
            assert_eq!(
                (v.detail >> 8) & 0xff,
                Grain::EndGrain as u32,
                "{}: end grain about the stored pith axis",
                sp.name
            );
        }
    }
}

/// The promoted stem is instanced in the tree's own bark material: its tone is the uncut
/// mesh's formula (`standing_tone`), its fade is solid (`1.0`, no LOD dither), and its
/// variation is the species' — for a birch too (marks ride the vertices, above).
#[test]
#[allow(clippy::cast_possible_truncation)]
fn bark_material_is_the_trees_own() {
    let seed = 12345;
    let expected_tone = (0.5 + 0.5 * crate::tree_draw::hash_signed(seed ^ 0x55)) as f32;
    assert!(
        (crate::tree_draw::standing_tone(seed) - expected_tone).abs() < 1e-7,
        "standing_tone is the uncut tree's tone formula"
    );
    for (i, sp) in species().iter().enumerate() {
        let paint = standing_paint(sp, &standing(i as u16, seed), &stem(&sp.wood));
        #[allow(clippy::cast_precision_loss)]
        let variation = sp.form.color_variation.clamp(0.0, 0.35) as f32;
        assert_eq!(
            paint.bark_material,
            Material::tree(expected_tone, 1.0, variation),
            "{}",
            sp.name
        );
        assert_eq!(paint.bark_heat, Some(creeer_render::SURROUNDINGS));
        assert_eq!(paint.bark_tone, 0.5, "{}: the trunk limb's tone", sp.name);
    }
}

/// Bark normals are smooth on the curved stem: the vertex where two facets meet carries
/// their averaged normal (pointing radially out, not along either facet), welded vertices
/// are unique per place, and there are far fewer than the flat count.
#[test]
#[allow(clippy::cast_possible_truncation)]
fn bark_normals_are_smooth_and_welded() {
    let solid = stem("spruce_green");
    let sp = &species()[0];
    let paint = standing_paint(sp, &standing(0, 99), &solid);
    let (bark, _, _, _) = solid_to_meshes(&solid, &paint);
    // Flat would be one vertex per ring vertex of every bark face.
    let flat: usize = solid
        .cells()
        .iter()
        .flat_map(|c| c.faces.iter())
        .filter(|f| f.surface == creeer_sim::solid::FaceSurface::Bark)
        .map(|f| f.ring.len())
        .sum();
    assert!(
        bark.vertices.len() < flat,
        "welded {} < flat {}",
        bark.vertices.len(),
        flat
    );
    // Unique normal per place (no faceted duplicates on this smooth stem).
    let mut seen: std::collections::BTreeMap<(i32, i32, i32), [f32; 3]> = Default::default();
    for v in &bark.vertices {
        let key = (
            (v.position[0] * 10_000.0).round() as i32,
            (v.position[1] * 10_000.0).round() as i32,
            (v.position[2] * 10_000.0).round() as i32,
        );
        match seen.get(&key) {
            Some(n) => assert_eq!(*n, v.normal, "one normal per place"),
            None => {
                seen.insert(key, v.normal);
            }
        }
    }
    // At the base ring's angle-0 vertex: its two facet normals sit ±18°
    // off radial; the averaged normal is radial to < 1°. The ring radius
    // is the area-exact 10-gon radius (ADR-0052 H8): vertices
    // sit at r·√(π/((n/2)·sin(2π/n))), not r.
    let scale =
        (std::f64::consts::PI / (5.0 * creeer_math::det::sin(std::f64::consts::TAU / 10.0))).sqrt();
    let vertex = bark
        .vertices
        .iter()
        .find(|v| {
            (Vec3::from(v.position) - Vec3::new(0.16 * scale as f32, 0.0, 0.0)).length() < 1e-4
        })
        .expect("the angle-0 base vertex");
    let n = Vec3::from(vertex.normal);
    assert!(
        n.dot(Vec3::X) > 0.999,
        "averaged normal is radial, got {n} (flat facets would dot 0.951)"
    );
}

/// The canonical frame is the uncut tree's frame: composing the leaned stem turn with the
/// solid's inverse turn gives the mesh turn exactly (zero pattern/placement pop), and the
/// canonical height of a vertex is its height up the stem.
#[test]
fn canonical_frame_is_the_mesh_frame() {
    let sp = &species()[0];
    let solid = stem(&sp.wood);
    let paint = standing_paint(sp, &standing(0, 4242), &solid);
    let (bark, _, _, to_mesh) = solid_to_meshes(&solid, &paint);
    let seed = 4242;
    let leaned = spine::leaned_stem_turn(DQuat::IDENTITY, seed, sp.form.trunk_curve);
    let mesh = spine::mesh_turn(DQuat::IDENTITY, seed, sp.form.trunk_curve);
    for v in [DVec3::X, DVec3::Y, DVec3::Z] {
        let got = (leaned * to_mesh) * v;
        let want = mesh * v;
        assert!((got - want).length() < 1e-9, "{v}: {got} vs {want}");
    }
    let (lo, hi) = bark
        .vertices
        .iter()
        .map(|v| v.position[1])
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), y| {
            (lo.min(y), hi.max(y))
        });
    assert!(lo.abs() < 1e-4 && (hi - 2.1).abs() < 1e-4, "{lo}..{hi}");
}

/// A standing stem's bark occlusion and collar height follow the trunk mesh's laws in
/// reference height (ground contact dark at the base, collar gone by 2 reference metres).
#[test]
fn trunk_bark_height_law_matches_the_mesh() {
    let sp = &species()[0];
    let mode = trunk_height_mode(sp, 0.3, 7);
    let s = match mode {
        HeightMode::Trunk { h_scale, .. } => h_scale,
        HeightMode::Flat => panic!("a trunk mode"),
    };
    assert_eq!(ao_height(mode, 0.0), (0.44, 0.0));
    assert!((ao_height(mode, 0.5 * s).1 - 0.25).abs() < 1e-6);
    assert_eq!(ao_height(mode, 3.0 * s).1, 1.0, "collar height saturates");
    assert!(ao_height(mode, 3.0 * s).0 > 0.9, "open above the flare");
}

/// Colours are carried in sRGB and converted once by the renderer: a matter colour reaches
/// the paint as its sRGB units (not pre-linearised — the old double conversion), and a
/// linear fallback constant is converted exactly once.
#[test]
fn colours_are_converted_once() {
    let stone = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::splat(0.2),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "granite",
        2700.0,
        None,
    );
    let paint = entity_paint(EntityId(9), &stone, Some([0xc4, 0xa1, 0x94]));
    let expected = [0xc4_u8, 0xa1, 0x94].map(|c| f32::from(c) / 255.0);
    assert_eq!(paint.natural_material.base_color, expected);
    assert!(
        paint.natural_material.base_color[2] > 0.5,
        "sRGB units, not linearised twice (linear would be ~0.36)"
    );

    let unknown_wood = stem("unobtainium_wood");
    let paint = entity_paint(EntityId(10), &unknown_wood, None);
    assert_eq!(paint.bark_token, None);
    assert!(paint.cut_token.is_some(), "cut token needs no species");
    assert_eq!(
        paint.bark_material.base_color,
        linear_srgb(crate::solid_meshes::BARK_LINEAR),
        "a linear fallback is converted to sRGB once"
    );
    assert_ne!(
        paint.bark_material.base_color,
        crate::solid_meshes::BARK_LINEAR,
        "and therefore not carried as if it already were sRGB"
    );
}

/// ADR-0057: the render of a solid is identical before and
/// after a store/load round trip of its current shape — stored tagged
/// cells draw round (bark token, round-grain cuts) exactly as played.
#[test]
fn render_is_identical_after_a_store_load_round_trip() {
    use creeer_math::codec::{Reader, Writer};
    use creeer_sim::solid::{FaceSurface, SolidCut};
    let mut solid = stem("spruce_green");
    let res = solid.apply(SolidCut::Wedge {
        point: DVec3::new(0.155, 0.0, 0.7),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth: 0.08,
        half_angle: 0.4,
        half_width: 0.2,
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed, "the played notch must bite");
    let sp = &species()[0];
    let paint = standing_paint(sp, &standing(0, 99), &solid);
    let (bark1, cut1, nat1, turn1) = solid_to_meshes(&solid, &paint);
    // Store/load: spec bytes out, solid back (the save/network path).
    let mut w = Writer::new();
    w.put(&solid.spec());
    let bytes = w.finish();
    let spec: creeer_sim::solid::codec::SolidSpec = Reader::new(&bytes).get().expect("decode");
    let loaded = SolidBody::from_spec(spec);
    assert_eq!(loaded.cells().len(), solid.cells().len());
    let (bark2, cut2, nat2, turn2) = solid_to_meshes(&loaded, &paint);
    assert_eq!(turn1, turn2);
    for (before, after) in [(&bark1, &bark2), (&cut1, &cut2), (&nat1, &nat2)] {
        assert_eq!(before.vertices, after.vertices, "render vertices differ");
        assert_eq!(before.indices, after.indices, "render indices differ");
    }
    assert!(
        !bark1.vertices.is_empty() && !cut1.vertices.is_empty(),
        "bark and cut both draw"
    );
}

/// An uncut stem has no cut wood at its ring boundaries: every frustum cell
/// tags both caps `CutWood`, and two cells share each interior ring, so those
/// caps are one internal bond face seen from both sides — the tan rings the
/// player saw at the foot and seam (2026-12-11). Only the recipe's true ends
/// may draw: the bottom cap (buried on a real standing stem), and the top only
/// when the paint does not say the trunk carries on above it (`open_top`: the
/// seam face is exterior to the solid — no second cell shares it — so the
/// generic cull cannot cover it and the paint must).
#[test]
fn an_uncut_stem_meshes_no_cut_wood() {
    let sp = &species()[0];
    let solid = stem(&sp.wood);
    let paint = standing_paint(sp, &standing(0, 12345), &solid);
    let (_, cut, _, _) = solid_to_meshes(&solid, &paint);
    // Canonical y is the solid's z: rings at 0, 0.7, 1.4, top 2.1 (open).
    assert_eq!(
        cut.indices.len() / 3,
        8,
        "only the bottom end's 10-gon fan: {} cut triangles",
        cut.indices.len() / 3
    );
    for &i in &cut.indices {
        let v = &cut.vertices[usize::try_from(i).expect("index")];
        assert!(
            v.position[1].abs() < 1e-4,
            "cut face at interior ring y={}",
            v.position[1]
        );
    }
    // A log's ends (no open seam): bottom and top caps, still no interiors.
    let mut log_paint = paint;
    log_paint.open_top = false;
    let (_, ends, _, _) = solid_to_meshes(&solid, &log_paint);
    assert_eq!(ends.indices.len() / 3, 16, "two end caps, no ring caps");
    for &i in &ends.indices {
        let v = &ends.vertices[usize::try_from(i).expect("index")];
        let y = f64::from(v.position[1]);
        assert!(
            y.abs() < 1e-4 || (y - 2.1).abs() < 1e-4,
            "cut face at interior ring y={y}"
        );
    }
}

/// On a wedge-cut solid the split sub-cells share cap faces at the ring the
/// wedge crosses (z = 0.7 here): those shared faces are internal and must not
/// draw as end-grain ledges inside the notch.
#[test]
fn a_cut_solid_culls_faces_shared_by_two_cells() {
    use creeer_sim::solid::{FaceSurface, SolidCut};
    let mut solid = stem("spruce_green");
    let res = solid.apply(SolidCut::Wedge {
        point: DVec3::new(0.155, 0.0, 0.7),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth: 0.08,
        half_angle: 0.4,
        half_width: 0.2,
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed, "the played notch must bite");
    let sp = &species()[0];
    let paint = standing_paint(sp, &standing(0, 99), &solid);
    let (_, cut, _, _) = solid_to_meshes(&solid, &paint);
    for tri in cut.indices.as_chunks::<3>().0 {
        let normal = Vec3::from(cut.vertices[usize::try_from(tri[0]).expect("index")].normal);
        if normal.y.abs() > 0.999 {
            for &i in tri {
                let y = f64::from(cut.vertices[usize::try_from(i).expect("index")].position[1]);
                assert!(
                    y.abs() < 1e-4,
                    "axial cut face at shared ring y={y} (seam top open, foot at 0)"
                );
            }
        }
    }
}
