use super::*;

/// For a convex mesh around the origin, every triangle must face away from the centre,
/// and every vertex normal must be unit length.
fn assert_convex_outward(mesh: &MeshData) {
    for v in &mesh.vertices {
        let n = Vec3::from(v.normal);
        assert!((n.length() - 1.0).abs() < 1e-5, "normal {n} not unit");
    }
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| Vec3::from(mesh.vertices[i as usize].position));
        let face = (b - a).cross(c - a);
        let centroid = (a + b + c) / 3.0;
        assert!(
            face.dot(centroid) > 0.0,
            "triangle {a} {b} {c} faces inwards"
        );
    }
}

#[test]
fn cuboid_is_closed_and_faces_outwards() {
    let mesh = MeshData::cuboid(Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(mesh.indices.len(), 36);
    assert_convex_outward(&mesh);
    let r = mesh.bounding_radius();
    assert!((r - 14f32.sqrt()).abs() < 1e-5);
}

#[test]
fn sphere_faces_outwards_with_radial_normals() {
    let mesh = MeshData::uv_sphere(2.0, 24, 12);
    assert_convex_outward(&mesh);
    for v in &mesh.vertices {
        let (p, n) = (Vec3::from(v.position), Vec3::from(v.normal));
        assert!((p.length() - 2.0).abs() < 1e-5);
        assert!(n.dot(p.normalize()) > 0.9999);
    }
    // 24 × (12 − 2) quads plus 2 × 24 pole triangles.
    assert_eq!(mesh.indices.len() / 3, 24 * 10 * 2 + 2 * 24);
}

#[test]
fn cylinder_faces_outwards() {
    let mesh = MeshData::cylinder(0.5, 1.0, 16);
    assert_convex_outward(&mesh);
    assert_eq!(mesh.indices.len() / 3, 16 * 4);
}

#[test]
fn arena_records_ranges_and_upload_once() {
    let mut arena = MeshArena::default();
    let a = arena.add(&MeshData::cuboid(Vec3::ONE));
    let b = arena.add(&MeshData::cylinder(1.0, 1.0, 8));
    assert_ne!(a, b);
    let range_b = arena.ranges[b.slot as usize];
    assert_eq!(range_b.first_index, 36);
    assert_eq!(range_b.base_vertex, 24);
    assert!(
        !range_b.model,
        "procedural meshes take their instance's material"
    );
    let mut model = MeshData::cuboid(Vec3::ONE);
    model.vertices[0].material = crate::vertex::pack_material(3, 1.0, 0.0);
    let c = arena.add(&model);
    assert!(
        arena.ranges[c.slot as usize].model,
        "a vertex naming a token makes a model"
    );
    // A round shape's levels: one mesh, a range for each level, after the others.
    let d = arena.add_levels(&crate::primitives::cylinder_levels(), Round::Cylinder);
    let levels = arena.meshes[d.slot as usize];
    assert_eq!((levels.first, levels.count), (3, 10));
    assert_eq!(arena.len(), 4);
    assert!((arena.ranges[3].error - crate::primitives::sagitta(6)).abs() < 1e-7);
    assert!(arena.take_upload().is_some());
    assert!(arena.take_upload().is_none(), "uploads only when changed");
}

/// A solid rebuilt on every blow must not orphan its old meshes in the arena:
/// replacing reuses the id, removing frees it, and the buffers stay bounded however
/// many replacements came before (compaction reclaims the dead ranges).
#[test]
fn replacing_and_removing_meshes_frees_their_ranges() {
    let mut arena = MeshArena::default();
    let mesh = MeshData::cuboid(Vec3::ONE);
    let id = arena.add(&mesh);
    let verts = mesh.vertices.len();
    for _ in 0..2000 {
        assert_eq!(arena.replace(id, &mesh), id, "the slot is reused");
    }
    assert_eq!(arena.len(), 1, "one live mesh after 2000 rebuilds");
    assert!(
        arena.vertices.len() < 8192 + verts,
        "dead ranges are reclaimed (bounded by the compaction threshold, not the \
         2000 rebuilds): {} vertices kept for a {}-vertex mesh",
        arena.vertices.len(),
        verts
    );
    let cylinder = MeshData::cylinder(1.0, 1.0, 8);
    let indices = cylinder.indices.len();
    let other = arena.add(&cylinder);
    assert_eq!(arena.len(), 2);
    arena.remove(id);
    assert_eq!(arena.len(), 1, "the removed mesh is no longer live");
    assert_eq!(
        arena.ranges[arena.meshes[other.slot as usize].first].index_count,
        u32::try_from(indices).expect("few indices"),
        "the surviving mesh still draws all its indices"
    );
    arena.remove(other);
    assert!(arena.is_empty());
    // The ranges vec itself is bounded by what is live (plus one compaction window of
    // tombstones), not by the 2000 rebuilds that passed through it.
    assert!(
        arena.ranges.len() < 512,
        "ranges kept: {} after 2000 rebuilds and both removals",
        arena.ranges.len()
    );
}

/// A stale id (its slot reused by a newer mesh) must not free the new tenant.
#[test]
fn a_stale_id_does_not_free_the_mesh_that_reused_its_slot() {
    let mut arena = MeshArena::default();
    let mesh = MeshData::cuboid(Vec3::ONE);
    let stale = arena.add(&mesh);
    arena.remove(stale);
    let tenant = arena.add(&mesh);
    assert_eq!(tenant.slot, stale.slot, "the slot is reused");
    assert_ne!(tenant.generation, stale.generation, "as a new generation");
    arena.remove(stale);
    assert_eq!(arena.len(), 1, "the tenant survives the stale remove");
    assert_eq!(
        arena.ranges[arena.meshes[tenant.slot as usize].first].index_count, 36,
        "and still draws"
    );
    // Replacing with the stale id likewise leaves the tenant alone (a fresh mesh is added).
    let fresh = arena.replace(stale, &mesh);
    assert_ne!(fresh, tenant);
    assert_eq!(arena.len(), 2);
    arena.remove(tenant);
    arena.remove(fresh);
    assert!(arena.is_empty());
}

/// M1 (audit-render-audio): a plain vertex's pattern id occupies the same detail byte as a
/// part vertex's grain id, and `CRYSTALS` (10) collides with `Grain::TreeBark` (10). A
/// patterned (plain) rock block is not a cutout mesh and must cast a plain shadow whatever
/// its pattern; only token/part vertices carry a grain classification.
#[test]
fn arena_classifies_crystal_pattern_as_plain_not_cutout() {
    let mut arena = MeshArena::default();
    let id = arena.add_levels(
        &crate::parts::patterned_box(crate::parts::CRYSTALS),
        Round::Box,
    );
    let levels = arena.meshes[id.slot as usize];
    for range in &arena.ranges[levels.first..levels.first + levels.count] {
        assert!(!range.cutout, "a plain patterned block is never a cutout");
        assert!(
            !range.model,
            "plain vertices take their instance's material"
        );
    }
}

/// M5 companion: more levels than the gather buckets hold must be refused at registration,
/// not accepted and then panicking late in the gather.
#[test]
#[should_panic(expected = "at most 16 levels of detail")]
fn add_levels_over_the_bucket_count_is_rejected_at_registration() {
    let mut arena = MeshArena::default();
    let levels: Vec<(MeshData, f32)> = (0..17)
        .map(|_| (MeshData::cuboid(Vec3::ONE), 0.0))
        .collect();
    let _ = arena.add_levels(&levels, Round::Box);
}
