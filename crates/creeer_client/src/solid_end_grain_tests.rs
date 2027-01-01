//! End grain (`solid_end_grain.rs`): both sides of a sever ring about the same stored pith
//! axis at the species' growth spacings, and the promoted stem's round surface deviates
//! from the *rendered* fluted mesh (its actual vertices) by no more than that mesh's own
//! peak-to-valley fluting plus the polygon sag.

use super::*;
use crate::solid_meshes::{SolidPaint, grain_to_up, plain_paints, solid_to_meshes};
use creeer_math::glam::{DQuat, DVec3};
use creeer_render::Material;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut, StemRing};
use creeer_sim::trees::{Species, Tree};

fn species() -> Vec<Species> {
    creeer_sim::trees::species::load(&creeer_data::Data::base()).expect("species")
}

#[allow(clippy::cast_possible_truncation)]
fn paint(growth: &creeer_sim::trees::species::Growth) -> SolidPaint {
    let (bark_material, inner) = plain_paints(None, true);
    SolidPaint {
        face: None,
        bark_token: None,
        marks_token: None,
        bark_tone: 0.5,
        open_ends: false,
        height: crate::solid_meshes::HeightMode::Flat,
        cut_token: Some(3),
        ring_width_m: growth.ring_width as f32,
        sapwood_m: growth.sapwood as f32,
        bark_m: growth.bark as f32,
        bark_material,
        bark_heat: None,
        cut_material: inner,
        cut_heat: None,
        natural_material: inner,
        natural_heat: None,
    }
}

/// The polygon surface radius (m) of an `n`-gon ring of area-exact radius `mean_r` at
/// tree-frame azimuth `theta` (vertices at `k·2π/n`, flats sagging by `cos(π/n)`).
fn polygon_radius(mean_r: f64, n: usize, theta: f64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let nf = n as f64;
    let circum = (std::f64::consts::PI
        / (0.5 * nf * creeer_math::det::sin(std::f64::consts::TAU / nf)))
    .sqrt();
    let phase = theta.rem_euclid(std::f64::consts::TAU / nf) - std::f64::consts::PI / nf;
    mean_r * circum * creeer_math::det::cos(std::f64::consts::PI / nf)
        / creeer_math::det::cos(phase)
}

#[test]
#[allow(clippy::cast_possible_truncation)]
fn both_sides_of_a_cut_ring_about_the_same_pith() {
    let sp = &species()[0];
    let tree = Tree::grow(sp, 5, 0.3);
    let rings = tree.stem_solid_rings(0.0, 6.0, DVec3::ZERO);
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: rings.clone(),
            sides: 20,
            bark: true,
            r#gen: creeer_sim::solid::STEM_GEN,
        },
        sp.wood.clone(),
        tree.density,
        Some(DVec3::Z),
    );
    solid.pith = tree.stem_pith_points(0.0, 6.0, DVec3::ZERO);
    let sever_z = 3.0;
    solid.apply(SolidCut::Plane {
        point: DVec3::new(0.0, 0.0, sever_z),
        normal: DVec3::Z,
        kerf: 0.003,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    let mut frags = solid.components_with_law(None);
    assert_eq!(frags.len(), 2);
    let turn = grain_to_up(DVec3::Z);
    let mut originals = Vec::new();
    for frag in &mut frags {
        // Recentring moves cells and pith to the piece's own centre; the frame and the mesh
        // are drawn from the uncut stem's origin (`grain_origin`), so both pieces keep the
        // stem's coordinates and the grain stays where it was.
        frag.recenter();
        let frame = EndGrainFrame::new(frag, turn).expect("a stem frame");
        // Canonical along = body z (grain +Z → canonical +Y, heights preserved).
        let (centre, outer_r) = frame.at(sever_z);
        let original = turn.conjugate() * centre;
        assert!(
            (original.z - sever_z).abs() < 1e-6,
            "at the sever: {original}"
        );
        assert!(outer_r > 0.05, "a stem section: {outer_r}");
        originals.push(original);
        // The meshed cut face carries this pith in its vertices.
        let (bark, cut_mesh, _, _) = solid_to_meshes(frag, &paint(&sp.growth));
        let _ = bark;
        assert!(!cut_mesh.indices.is_empty(), "cut faces meshed");
        let on_sever = cut_mesh
            .vertices
            .iter()
            .filter(|v| {
                ((v.position[1] as f64) - sever_z).abs() < 0.01
                    && ((v.detail >> 8) & 0xff) == creeer_render::Grain::EndGrain as u32
            })
            .count();
        assert!(on_sever >= 3, "end-grain vertices at the sever: {on_sever}");
        // Ring spacing in the packed bytes is the species' (1/ring_width lines per m).
        let v = cut_mesh
            .vertices
            .iter()
            .find(|v| ((v.detail >> 8) & 0xff) == creeer_render::Grain::EndGrain as u32)
            .expect("end grain vertex");
        let lines = 40.0 + 8.0 * ((v.detail >> 16) & 0xff) as f32;
        let expect = 1.0 / sp.growth.ring_width as f32;
        assert!(
            (lines - expect).abs() <= 4.0,
            "ring lines {lines} vs species {expect}"
        );
    }
    assert!(
        (originals[0] - originals[1]).length() < 1e-6,
        "same pith both sides: {} vs {}",
        originals[0],
        originals[1]
    );
    // Off the axis: the grown bow/lean puts the pith off-centre at this height.
    assert!(
        originals[0].truncate().length() > 0.005,
        "pith off-centre with lean/bow: {}",
        originals[0].truncate()
    );
}

#[test]
#[allow(clippy::cast_possible_truncation)]
fn promoted_surface_matches_the_rendered_mesh_vertices() {
    // The deviation the player could see: promoted solid surface vs the standing mesh's
    // actual LOD0 vertices, ring by ring. Bound: the mesh ring's own peak-to-valley
    // fluting (measured from its vertices) + polygon sag + 1 mm.
    let species = species();
    let palette = creeer_art::Palette::from_data(&creeer_data::Data::base()).expect("palette");
    let token = |name: &str| u16::try_from(palette.index(name).expect(name)).expect("few tokens");
    for sp in &species {
        let (seed, data) = crate::tree_draw::variant_skeleton(sp, 0);
        let spec =
            crate::tree_draw::tree_spec(sp, token(&sp.tokens.bark), None, token(&sp.tokens.leaves));
        let variants = creeer_render::tree_mesh::build_variants(&spec, &[(seed, data.clone())]);
        let wood = &variants[0].wood[0];
        // The archetype solid: rings on the skeleton nodes at their mean radii.
        let skel = creeer_sim::trees::skeleton::variant(sp, 0);
        let trunk = &skel.branches[0];
        let rings: Vec<StemRing> = trunk
            .nodes
            .iter()
            .map(|n| StemRing {
                center: n.pos,
                radius: n.mean_radius.max(0.008),
            })
            .collect();
        let mut solid = SolidBody::from_base(
            SolidBase::CurvedStem {
                rings,
                sides: 20,
                bark: true,
                r#gen: creeer_sim::solid::STEM_GEN,
            },
            sp.wood.clone(),
            sp.density,
            Some(DVec3::Z),
        );
        solid.pith = trunk.nodes.iter().map(|n| n.pos).collect();
        for node in &trunk.nodes {
            let z = node.pos.z;
            if !(1.2..3.0).contains(&z) {
                continue;
            }
            // Rendered verts at this ring height (mesh frame: y = tree z), in the trunk
            // surface band about the node axis point.
            let axis_mesh =
                creeer_math::glam::Vec3::new(node.pos.x as f32, z as f32, -(node.pos.y as f32));
            let mut radii: Vec<(f64, f64)> = Vec::new(); // (theta_tree, rendered radius)
            for v in &wood.vertices {
                let dy = (f64::from(v.position[1]) - z).abs();
                if dy > 0.02 {
                    continue;
                }
                let dx = f64::from(v.position[0]) - f64::from(axis_mesh.x);
                let dz = f64::from(v.position[2]) - f64::from(axis_mesh.z);
                let r = (dx * dx + dz * dz).sqrt();
                if r < 0.4 * node.mean_radius || r > 1.8 * node.mean_radius {
                    continue;
                }
                radii.push((creeer_math::det::atan2(-dz, dx), r));
            }
            assert!(
                radii.len() >= 10,
                "{} z {z:.2}: {} rendered ring verts",
                sp.name,
                radii.len()
            );
            let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
            for &(_, r) in &radii {
                lo = lo.min(r);
                hi = hi.max(r);
            }
            let sag = node.mean_radius * 0.004;
            for &(theta, r_render) in &radii {
                let r_solid = polygon_radius(node.mean_radius, 20, theta);
                let dev = (r_render - r_solid).abs();
                assert!(
                    dev <= (hi - lo) + sag + 0.001,
                    "{} z {z:.2} θ {theta:.2}: dev {dev:.4} vs mesh p2v {:.4} + sag {sag:.4}",
                    sp.name,
                    hi - lo
                );
            }
        }
    }
}

#[test]
#[allow(clippy::cast_possible_truncation)]
fn paint_uses_the_species_growth() {
    // Growth data reaches the paint (no dead data): standing paint carries the species'
    // ring width/sapwood/bark, and a species-less solid falls back to the spruce-like
    // default (documented in solid_paint).
    let sp = &species()[3]; // oak
    let standing = crate::solid_view::standing_paint(
        sp,
        &creeer_sim::trees::Standing {
            id: 1,
            base: DVec3::ZERO,
            turn: DQuat::IDENTITY,
            species: 3,
            seed: 9,
            dbh: 0.5,
        },
        &SolidBody::from_base(
            SolidBase::Box {
                half: DVec3::splat(0.1),
                surface: FaceSurface::CutWood,
            },
            sp.wood.clone(),
            sp.density,
            Some(DVec3::Z),
        ),
    );
    assert_eq!(standing.ring_width_m, sp.growth.ring_width as f32);
    assert_eq!(standing.sapwood_m, sp.growth.sapwood as f32);
    assert_eq!(standing.bark_m, sp.growth.bark as f32);
    let _ = Material::dielectric([1.0; 3], 1.0);
}
