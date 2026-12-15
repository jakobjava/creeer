//! Failing-first tests for the art-validator audit minors m22-m27
//! (`docs/audits/audit-render-audio-ui.md`): non-finite vertex data slipping
//! past the validator, unbounded ground decoratives, cyclic glTF node graphs
//! hanging pack load, unchecked ground ranges, unvalidated manifest levels,
//! and nondeterministic or silently skipped facet reporting.

use crate::ground::Ground;
use crate::model::{Class, Entry, Model, Vertex};
use crate::model_check::check;
use crate::model_skin::{Bone, Part};
use crate::palette::Palette;
use creeer_data::Data;
use std::collections::BTreeSet;
use std::time::Duration;

fn palette() -> Palette {
    Palette::from_data(&Data::base()).expect("the base palette")
}

fn entry(lo: [f64; 3], hi: [f64; 3], levels: Option<[f32; 3]>) -> Entry {
    Entry {
        name: "test".into(),
        file: "models/test.glb".into(),
        class: Class::Item,
        bounds: (lo, hi),
        levels,
    }
}

fn entry_for(model: &Model, levels: Option<[f32; 3]>) -> Entry {
    let (lo, hi) = model.bounds();
    entry(
        [f64::from(lo.x), f64::from(lo.y), f64::from(lo.z)],
        [f64::from(hi.x), f64::from(hi.y), f64::from(hi.z)],
        levels,
    )
}

fn vertex(position: [f32; 3]) -> Vertex {
    Vertex {
        position,
        normal: [0.0, 1.0, 0.0],
        token: 0,
        occlusion: 1.0,
        wear: 0.0,
        tone: 0.5,
        height: 0.0,
        grain: [0.0; 2],
        bones: [0; 4],
        weights: [0.0; 4],
    }
}

/// A unit square in the y = 0 plane as two triangles, facing up.
fn square_model() -> Model {
    let vertices = [
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
    ]
    .map(vertex);
    Model {
        vertices: vertices.to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
        bones: Vec::new(),
        parts: Vec::new(),
    }
}

/// One triangle of its own (its own vertices), recorded as a part at `level`.
fn add_part(model: &mut Model, piece: &str, level: u8) {
    #[allow(clippy::cast_precision_loss)] // a handful of vertices
    let n = model.vertices.len() as f32;
    let base = u32::try_from(model.vertices.len()).expect("small");
    let first = model.indices.len();
    model.vertices.push(vertex([n, 0.0, 0.0]));
    model.vertices.push(vertex([n + 1.0, 0.0, 0.0]));
    model.vertices.push(vertex([n, 0.0, 1.0]));
    model.indices.extend_from_slice(&[base, base + 1, base + 2]);
    model.parts.push(Part {
        piece: piece.into(),
        region: "torso".into(),
        level,
        first,
        count: model.indices.len() - first,
    });
}

/// Eight translated copies of one bent sheet: two triangles meeting at a right angle along a
/// 1 m edge. Translated copies have exactly equal excess over their limit (integer
/// coordinates, identical edge vectors), so the worst facet is an exact tie.
fn tied_copies_model() -> Model {
    let mut model = Model::default();
    for k in 0..8u32 {
        #[allow(clippy::cast_precision_loss)] // a few copies, whole metres
        let y = 10.0 * k as f32;
        let base = u32::try_from(model.vertices.len()).expect("small");
        model.vertices.push(vertex([0.0, y, 0.0])); // A, the shared edge's first end
        model.vertices.push(vertex([1.0, y, 0.0])); // B, its second end
        model.vertices.push(vertex([0.0, y + 1.0, 0.0])); // C, in the y = k plane
        model.vertices.push(vertex([0.0, y, 1.0])); // D, in the z = 0 plane
        model
            .indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 3, base + 1]);
    }
    model
}

/// A binary glTF of a unit square, with the given node list, scene roots and indices.
fn glb(nodes: &str, scene_nodes: &str, indices: &[u32]) -> Vec<u8> {
    let positions: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
    ];
    let normals: [[f32; 3]; 4] = [[0.0, 1.0, 0.0]; 4];
    let floats = |v: &[[f32; 3]]| v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
    let mut bin: Vec<u8> = Vec::new();
    let (mut views, mut accessors) = (Vec::new(), Vec::new());
    let mut view = |bin: &mut Vec<u8>, bytes: Vec<u8>| {
        let at = bin.len();
        bin.extend_from_slice(&bytes);
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        views.push(format!(
            r#"{{"buffer":0,"byteOffset":{at},"byteLength":{}}}"#,
            bytes.len()
        ));
        views.len() - 1
    };
    let p = view(&mut bin, floats(&positions));
    let n = view(&mut bin, floats(&normals));
    let i = view(
        &mut bin,
        indices.iter().flat_map(|x| x.to_le_bytes()).collect(),
    );
    accessors.push(format!(r#"{{"bufferView":{p},"componentType":5126,"count":4,"type":"VEC3","min":[0.0,0.0,0.0],"max":[1.0,0.0,1.0]}}"#));
    accessors.push(format!(
        r#"{{"bufferView":{n},"componentType":5126,"count":4,"type":"VEC3"}}"#
    ));
    accessors.push(format!(
        r#"{{"bufferView":{i},"componentType":5125,"count":{},"type":"SCALAR"}}"#,
        indices.len()
    ));
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[{scene_nodes}]}}],"nodes":[{nodes}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":2,"material":0}}]}}],"materials":[{{"name":"steel"}}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#,
        accessors.join(","),
        views.join(","),
        bin.len()
    );
    let mut json = json.into_bytes();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let total = 12 + 8 + json.len() + 8 + bin.len();
    let mut out = Vec::new();
    let word = |x: usize| u32::try_from(x).expect("small").to_le_bytes();
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&word(total));
    out.extend_from_slice(&word(json.len()));
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&word(bin.len()));
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

#[test]
fn validator_rejects_nan_vertex() {
    let base = square_model();
    let entry = entry_for(&base, None);
    assert!(
        check(&base, &entry).is_empty(),
        "{:#?}",
        check(&base, &entry)
    );

    let mut nan_position = base.clone();
    nan_position.vertices[0].position[0] = f32::NAN;
    let problems = check(&nan_position, &entry).join("\n");
    assert!(problems.contains("finite"), "{problems}");
    assert!(problems.contains("position"), "{problems}");
    assert!(nan_position.bounds().0.x.is_nan(), "bounds ignore NaN");

    let mut nan_weight = base.clone();
    nan_weight.bones = vec![Bone {
        name: "bone".into(),
        head: [0.0; 3],
    }];
    for v in &mut nan_weight.vertices {
        v.weights = [1.0, 0.0, 0.0, 0.0];
    }
    nan_weight.vertices[1].weights = [f32::NAN, 0.0, 0.0, 0.0];
    let problems = check(&nan_weight, &entry).join("\n");
    assert!(problems.contains("weight"), "{problems}");

    let mut bad_masks = base.clone();
    bad_masks.vertices[0].tone = 1.7;
    bad_masks.vertices[1].occlusion = -3.0;
    let problems = check(&bad_masks, &entry).join("\n");
    assert!(problems.contains("mask"), "{problems}");
}

#[test]
fn decoratives_reject_unbounded_density_and_width() {
    let data = Data::base();
    let palette = palette();
    let rocks = ["soil", "gravel", "granite", "sandstone"];
    let mut ground = Ground::from_data(&data).expect("the base ground");

    let dense = ground
        .decoratives
        .iter_mut()
        .find(|d| d.shape == crate::ground::Shape::Tuft)
        .expect("a tuft");
    dense.per_m2 = 1e9;
    let problems = ground.problems(&palette, &rocks).join("\n");
    assert!(problems.contains("per_m2"), "{problems}");

    let wide = ground
        .decoratives
        .iter_mut()
        .find(|d| d.shape == crate::ground::Shape::Tuft)
        .expect("a tuft");
    wide.per_m2 = 8.0;
    wide.width = (0.06, 60.0);
    let problems = ground.problems(&palette, &rocks).join("\n");
    assert!(
        problems.contains("wide") || problems.contains("width"),
        "{problems}"
    );
}

#[test]
fn cyclic_nodes_error_not_hang() {
    let bytes = glb(
        r#"{"children":[1],"mesh":0},{"children":[0]}"#,
        "0",
        &[0, 1, 2, 0, 2, 3],
    );
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let palette = palette();
        let _ = tx.send(match Model::read(&bytes, &palette) {
            Ok(_) => Ok(()),
            Err(e) => Err(e),
        });
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Err(e)) => assert!(e.contains("cycl"), "{e}"),
        Ok(Ok(())) => panic!("a cyclic node graph read as a model"),
        Err(_) => panic!("a cyclic node graph did not return within 5 s"),
    }

    // A shared subtree (a diamond, no cycle) reads promptly.
    let diamond = glb(
        r#"{"children":[1,2]},{"children":[3]},{"children":[3]},{"mesh":0}"#,
        "0",
        &[0, 1, 2, 0, 2, 3],
    );
    assert!(Model::read(&diamond, &palette()).is_ok());
}

#[test]
fn ground_problems_flags_bad_slope_patch_latitude() {
    let data = Data::base();
    let palette = palette();
    let rocks = ["soil", "gravel", "granite", "sandstone"];
    let mut ground = Ground::from_data(&data).expect("the base ground");
    let layer = ground
        .layers
        .iter_mut()
        .find(|l| l.name == "grass")
        .expect("the grass layer");
    layer.slope = -5.0;
    layer.patch = f64::INFINITY;
    layer.grain = f64::INFINITY;
    layer.latitude = (200.0, 300.0);
    let problems = ground.problems(&palette, &rocks).join("\n");
    assert!(problems.contains("slope"), "{problems}");
    assert!(problems.contains("patch"), "{problems}");
    assert!(problems.contains("latitude"), "{problems}");
}

#[test]
fn validator_rejects_negative_levels() {
    let model = square_model();
    let entry = entry_for(&model, Some([0.0, -0.5, 0.0366]));
    let problems = check(&model, &entry).join("\n");
    assert!(problems.contains("levels"), "{problems}");
}

#[test]
fn missing_level_piece_is_reported() {
    let mut model = Model::default();
    for level in [0u8, 1, 2] {
        add_part(&mut model, "body", level);
    }
    for level in [0u8, 2] {
        add_part(&mut model, "vest", level);
    }
    let entry = entry_for(&model, None);
    let problems = check(&model, &entry).join("\n");
    assert!(problems.contains("vest"), "{problems}");
    assert!(problems.contains("level 1"), "{problems}");
}

#[test]
fn worst_facet_stable_across_runs() {
    let model = tied_copies_model();
    let entry = entry_for(&model, None);
    let mut ats = BTreeSet::new();
    for _ in 0..32 {
        let problems = check(&model, &entry);
        let straying = problems
            .iter()
            .find(|p| p.contains("strays"))
            .unwrap_or_else(|| panic!("no strays problem in {problems:#?}"));
        let at = straying
            .split(" strays")
            .next()
            .expect("a strays report")
            .split(" at ")
            .last()
            .expect("an at in the report")
            .to_string();
        ats.insert(at);
    }
    assert_eq!(ats.len(), 1, "the worst facet moved between runs: {ats:?}");
    // The documented tie rule: the lexicographically smallest reported point wins.
    assert_eq!(
        ats.iter().next().map(String::as_str),
        Some("[0.0, 0.0, 0.0]")
    );
}

#[test]
fn odd_index_count_is_rejected_at_read() {
    let bytes = glb(r#"{"mesh":0}"#, "0", &[0, 1, 2, 0]);
    let error = Model::read(&bytes, &palette()).expect_err("four indices read as triangles");
    assert!(error.contains("divisible by 3"), "{error}");
}

#[test]
fn validator_reports_non_manifold_edges() {
    let mut model = square_model();
    // A third apex on the square's diagonal: that edge now has three triangles.
    model.vertices.push(vertex([0.5, 1.0, 0.5]));
    let apex = u32::try_from(model.vertices.len() - 1).expect("small");
    model.indices.extend_from_slice(&[0, 2, apex]);
    let entry = entry_for(&model, None);
    let problems = check(&model, &entry).join("\n");
    assert!(problems.contains("non-manifold"), "{problems}");
}
