//! Persistence round-trips of cut solids and their detached pieces (task:
//! generic persistence and round-trip tests). Every test drives the world
//! only through the player's hands (law 12): held tools, aimed strikes.

use crate::world::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Target;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

fn recipe_item(name: &str) -> creeer_sim::items::Item {
    let data = creeer_data::Data::base();
    let densities = creeer_sim::items::kit::Densities::from_data(&data).expect("densities");
    let tool = creeer_sim::tools::Recipe::all(&data)
        .expect("tools")
        .into_iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no tool {name}"));
    tool.item(&densities).expect("the recipe builds")
}

/// A 300 x 120 x 50 mm slab beside Ada, grain along local X.
fn slab_world(material: &str) -> (ServerWorld, EntityId, EntityId, DVec3) {
    let (mut w, ada, _t, _tree, east) = crate::world::trees_tests::axehand();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    crate::world::trees_tests::put(&mut w, ada, feet);
    crate::world::trees_tests::wait(&mut w, ada, 10);
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.06, 0.025),
            surface: FaceSurface::CutWood,
        },
        material,
        800.0,
        Some(DVec3::X),
    );
    let spot = w.ground_under(feet + east * 0.55);
    let turn = DQuat::from_rotation_arc(DVec3::Z, up);
    let body = crate::world::solids::body_for_solid(
        &solid,
        spot + up * 0.03,
        turn,
        w.items.densities.as_ref(),
    )
    .expect("slab body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    crate::world::trees_tests::wait(&mut w, ada, 60);
    let beside = w.ground_under(spot - east * 0.45);
    crate::world::trees_tests::put(&mut w, ada, beside);
    crate::world::trees_tests::wait(&mut w, ada, 10);
    (w, ada, id, east)
}

fn hold(w: &mut ServerWorld, ada: EntityId, item: creeer_sim::items::Item) {
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.put_in_hands(ada, item).expect("in the hands");
    crate::world::trees_tests::wait(w, ada, 30);
}

/// One Use-press aimed at `local` in the piece's own frame, waited out.
fn press(w: &mut ServerWorld, ada: EntityId, piece: EntityId, local: DVec3) {
    let Some(idx) = w.index(piece) else {
        return;
    };
    let s = &w.world.bodies[idx].structure;
    let at = match w.piece_world_pose(piece) {
        Some((p, t)) => p + t * local,
        None => s.position[0] + s.orientation[0] * local,
    };
    let now = w.tick as f64;
    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(piece),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    )
    .ok();
    for _ in 0..80 {
        if !w.swing_active(ada) {
            break;
        }
        crate::world::trees_tests::wait(w, ada, 10);
    }
}

/// The mesh truth of a solid: vertices and faces bit for bit.
fn meshsig(s: &SolidBody) -> String {
    let mut v: Vec<String> = Vec::new();
    for c in s.cells().iter() {
        v.push(format!("{:?}", c.vertices));
        v.push(format!(
            "{:?}",
            c.faces
                .iter()
                .map(|f| (f.normal, f.offset.to_bits(), &f.ring, f.surface))
                .collect::<Vec<_>>()
        ));
    }
    v.join("|")
}

fn reload(w: &ServerWorld) -> ServerWorld {
    let save = w.to_save();
    let bytes = save.to_bytes();
    let back_save = creeer_sim::save::Save::from_bytes(&bytes).expect("save reads");
    ServerWorld::from_save(
        creeer_data::Data::base(),
        back_save,
        crate::world::tests::terrain(),
    )
}

#[test]
fn a_partially_cut_slab_with_an_opening_keeps_its_mesh_material_and_pose() {
    let (mut w, ada, slab, east) = slab_world("spruce_green");
    hold(&mut w, ada, recipe_item("axe"));
    // Asymmetric notches from both ends at different heights.
    for i in 0..4 {
        let Some(si) = w.index(slab) else {
            break;
        };
        let sp = w.world.bodies[si].structure.position[0];
        let spot = w.ground_under(sp - east * 0.45);
        crate::world::trees_tests::put(&mut w, ada, spot);
        crate::world::trees_tests::wait(&mut w, ada, 10);
        press(
            &mut w,
            ada,
            slab,
            if i % 2 == 0 {
                DVec3::new(0.14, 0.02, 0.01)
            } else {
                DVec3::new(-0.14, -0.02, -0.01)
            },
        );
    }
    hold(&mut w, ada, recipe_item("auger_10"));
    press(&mut w, ada, slab, DVec3::new(0.0, 0.0, 0.024));
    let tid = if w.solids.bodies.contains_key(&slab) {
        slab
    } else {
        *w.solids.bodies.keys().next().expect("a solid remains")
    };
    let s0 = w.solids.bodies[&tid].clone();
    let mesh = meshsig(&s0);
    let mat = s0.material.clone();
    let mass = s0.mass();
    let idx = w.index(tid).expect("in the world");
    let pose = (
        w.world.bodies[idx].structure.position[0],
        w.world.bodies[idx].structure.orientation[0],
    );
    let back = reload(&w);
    let l = back
        .solids
        .bodies
        .get(&tid)
        .expect("the cut solid survives save/load");
    assert_eq!(
        meshsig(l),
        mesh,
        "cut cells' mesh must round-trip bit for bit"
    );
    assert_eq!(l.material, mat);
    assert!((l.mass() - mass).abs() <= 1e-9 * mass, "mass is kept");
    let bidx = back.index(tid).expect("the body survives");
    let b = &back.world.bodies[bidx].structure;
    assert!((b.position[0] - pose.0).length() < 1e-6, "pose is kept");
    assert!(b.orientation[0].dot(pose.1) > 0.999999999, "turn is kept");
}

#[test]
fn severed_pieces_round_trip_and_stay_workable() {
    let (mut w, ada, slab, east) = slab_world("spruce_green");
    hold(&mut w, ada, recipe_item("axe"));
    let mut severed = false;
    for _ in 0..20 {
        let Some(si) = w.index(slab) else {
            break;
        };
        let sp = w.world.bodies[si].structure.position[0];
        let spot = w.ground_under(sp - east * 0.45);
        crate::world::trees_tests::put(&mut w, ada, spot);
        crate::world::trees_tests::wait(&mut w, ada, 10);
        press(&mut w, ada, slab, DVec3::new(0.14, 0.02, 0.01));
        press(&mut w, ada, slab, DVec3::new(-0.14, -0.02, -0.01));
        if !w.solids.bodies.contains_key(&slab) {
            severed = true;
            break;
        }
    }
    assert!(severed, "the slab parts under the blows");
    let ids: Vec<EntityId> = w.solids.bodies.keys().copied().collect();
    assert!(ids.len() >= 2, "detached pieces exist");
    let before: Vec<(EntityId, String, String, f64)> = ids
        .iter()
        .map(|id| {
            let s = &w.solids.bodies[id];
            (*id, meshsig(s), s.material.clone(), s.mass())
        })
        .collect();
    let mut back = reload(&w);
    for (id, mesh, mat, mass) in &before {
        let l = back
            .solids
            .bodies
            .get(id)
            .unwrap_or_else(|| panic!("piece {id:?} survives save/load"));
        assert_eq!(
            meshsig(l),
            *mesh,
            "piece {id:?} mesh round-trips bit for bit"
        );
        assert_eq!(&l.material, mat);
        assert!((l.mass() - mass).abs() <= 1e-9 * mass, "piece mass kept");
    }
    let mut victim = ids[0];
    for id in &ids {
        if back.solids.bodies[id].mass() > back.solids.bodies[&victim].mass() {
            victim = *id;
        }
    }
    let vol_before = back.solids.bodies[&victim].volume();
    // A detached piece stays workable after the reload: a player-held blow
    // on it removes matter (public path, law 12).
    let ada2 = back.avatar_of("ada");
    hold(&mut back, ada2, recipe_item("axe"));
    let spot2 = {
        let idx = back.index(victim).expect("victim in the world");
        back.world.bodies[idx].structure.position[0]
    };
    let beside2 = back.ground_under(spot2 - east * 0.45);
    crate::world::trees_tests::put(&mut back, ada2, beside2);
    crate::world::trees_tests::wait(&mut back, ada2, 10);
    press(&mut back, ada2, victim, DVec3::new(0.05, 0.0, 0.0));
    crate::world::trees_tests::wait(&mut back, ada2, 60);
    let vol_after = back
        .solids
        .bodies
        .get(&victim)
        .map(|s| s.volume())
        .unwrap_or(0.0);
    assert!(
        vol_after < vol_before - 1e-12 || !back.solids.bodies.contains_key(&victim),
        "a loaded piece still yields matter to a held blow"
    );
}
