//! The bench stance (ADR 00XX): Take at a qualifying bench top takes the
//! stance, Take again leaves it, a movement key leaves it and still moves,
//! hands holding a body are refused, and none of it touches the physics.

use super::solids::body_for_solid;
use super::tests::world;
use super::trees_tests::{put, wait};
use super::*;
use creeer_net::message::Target;
use creeer_sim::solid::{FaceSurface, SolidBody, shapes};

/// A bench built as one analytic solid for the test (test-only spawn): a top
/// slab 1.6 x 0.6 m at 0.90 m on four legs, standing on the flattest ground
/// near the spawn, with ada beside its long edge. Returns the world, ada,
/// the bench, and the aim point on its top near ada's side (world).
fn bench() -> (ServerWorld, EntityId, EntityId, DVec3) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let spawn = w.spawn();
    let up = spawn.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    // The flattest spot in a small grid (the same staging the log tests use).
    let flattest = |w: &ServerWorld| {
        let mut spot = w.ground_under(spawn);
        let mut best = f64::INFINITY;
        for a in -4..=4 {
            for b in -4..=4 {
                #[allow(clippy::cast_precision_loss)]
                let c = spawn + east * (0.5 * a as f64) + north * (0.5 * b as f64);
                let h = |q: DVec3| w.ground_under(q).dot(up);
                let score = (h(c + east * 0.5) - h(c - east * 0.5)).abs()
                    + (h(c + north * 0.5) - h(c - north * 0.5)).abs();
                if score < best {
                    best = score;
                    spot = w.ground_under(c);
                }
            }
        }
        spot
    };
    let feet = flattest(&w);
    let bx = |centre: DVec3, half: DVec3| {
        shapes::cell_box(centre, half, FaceSurface::CutWood).expect("a box cell")
    };
    let mut cells = vec![bx(DVec3::new(0.0, 0.86, 0.0), DVec3::new(0.8, 0.04, 0.3))];
    for x in [-0.7, 0.7] {
        for z in [-0.2, 0.2] {
            cells.push(bx(DVec3::new(x, 0.41, z), DVec3::new(0.05, 0.41, 0.05)));
        }
    }
    let mut solid = SolidBody::from_cells(cells, "spruce_c24", 500.0, Some(DVec3::X));
    let turn = crate::things::upright(feet);
    let shift = solid.recenter();
    let pos = feet + turn * shift;
    let body = body_for_solid(&solid, pos, turn, w.items.densities.as_ref()).expect("bench body");
    let id = w.add_unlifted(body);
    w.solids.bodies.insert(id, solid);
    wait(&mut w, ada, 30);
    // Ada stands at the bench's long edge, inside arm's reach of its top.
    let (bp, bt) = {
        let s = &w.world.bodies[w.index(id).unwrap()].structure;
        (s.position[0], s.orientation[0])
    };
    let depth = bt * DVec3::Z;
    let centre_ground = bp - bt * shift;
    let ada_feet = w.ground_under(centre_ground - depth * 0.55);
    put(&mut w, ada, ada_feet);
    wait(&mut w, ada, 30);
    let at = aim_point(&w, id);
    (w, ada, id, at)
}

/// The point on the bench top near ada's side, as it stands now: the top
/// face's centre in the solid's (recentred) frame, stepped toward ada.
fn aim_point(w: &ServerWorld, id: EntityId) -> DVec3 {
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let (pos, turn) = (s.position[0], s.orientation[0]);
    let solid = &w.solids.bodies[&id];
    let (lo, hi) = solid.bounds().expect("bench bounds");
    let top_local = DVec3::new(0.5 * (lo.x + hi.x), hi.y, -0.15);
    pos + turn * top_local
}

fn target_at(w: &ServerWorld, id: EntityId, at: DVec3) -> Target {
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Target {
        body: Some(id),
        at,
        seen,
    }
}

/// Every solid's pose bits and revision: the physics-invariance snapshot.
fn snapshot(w: &ServerWorld) -> Vec<(EntityId, u64, u64, u32, f64)> {
    w.solids
        .bodies
        .iter()
        .map(|(id, solid)| {
            let s = &w.world.bodies[w.index(*id).unwrap()].structure;
            (
                *id,
                s.position[0].x.to_bits() ^ s.position[0].y.to_bits() ^ s.position[0].z.to_bits(),
                s.orientation[0].x.to_bits(),
                solid.revision,
                solid.mass(),
            )
        })
        .collect()
}

#[test]
fn take_at_a_bench_top_takes_the_stance_and_take_again_leaves_it() {
    let (mut w, ada, id, at) = bench();
    let before = snapshot(&w);
    w.apply(
        &Command::Stance {
            target: target_at(&w, id, at),
            on: true,
        },
        Some(ada),
    )
    .unwrap();
    let stance = w.stance_of(ada).expect("the stance is taken");
    assert_eq!(stance.body, id, "at the bench aimed at");
    assert!(
        (stance.point - at).length() < 0.05,
        "anchor {} near the aim {at}",
        stance.point
    );
    assert_eq!(snapshot(&w), before, "taking the stance moves no physics");
    // Take again at the same top leaves it — explicitly, and still nothing moves.
    w.apply(
        &Command::Stance {
            target: target_at(&w, id, at),
            on: false,
        },
        Some(ada),
    )
    .unwrap();
    assert!(w.stance_of(ada).is_none(), "left");
    assert_eq!(snapshot(&w), before, "leaving the stance moves no physics");
    let told: Vec<_> = w
        .take_stances()
        .into_iter()
        .map(|(_, s)| s.is_some())
        .collect();
    assert_eq!(told, vec![true, false], "told to the player each change");
}

#[test]
fn a_movement_key_clears_the_stance_and_still_moves_the_avatar() {
    let (mut w, ada, id, at) = bench();
    w.apply(
        &Command::Stance {
            target: target_at(&w, id, at),
            on: true,
        },
        Some(ada),
    )
    .unwrap();
    assert!(w.stance_of(ada).is_some());
    let centre = |w: &ServerWorld| w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let was = centre(&w);
    let up = was.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let walk = AvatarInput {
        walk: east * 1.5,
        ..AvatarInput::default()
    };
    for _ in 0..30 {
        w.steer(ada, &walk);
        w.step();
    }
    assert!(w.stance_of(ada).is_none(), "walking off leaves the stance");
    assert!(
        (centre(&w) - was).length() > 0.2,
        "and the walk itself was processed: {} m",
        (centre(&w) - was).length()
    );
    // A jump alone leaves it too.
    let at2 = aim_point(&w, id);
    if w.apply(
        &Command::Stance {
            target: target_at(&w, id, at2),
            on: true,
        },
        Some(ada),
    )
    .is_ok()
    {
        w.steer(
            ada,
            &AvatarInput {
                jump: true,
                ..AvatarInput::default()
            },
        );
        assert!(w.stance_of(ada).is_none(), "jumping leaves it");
    }
}

#[test]
fn hands_holding_a_body_are_refused_but_a_tool_is_fine() {
    let (mut w, ada, id, at) = bench();
    // A body in the hands: a box beside ada, grabbed as a player grabs it.
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = centre.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let box_at = w.ground_under(centre + east * 0.8) + up * 0.21;
    w.apply(&Command::Box(box_at), Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    let box_id = w
        .ids()
        .iter()
        .copied()
        .find(|&x| x != ada && x != id)
        .expect("the box");
    let bp = w.world.bodies[w.index(box_id).unwrap()].structure.position[0];
    w.apply(
        &Command::Grab(target_at(&w, box_id, bp + up * 0.2)),
        Some(ada),
    )
    .unwrap();
    assert_eq!(w.carried(ada), Some(box_id), "holding the box");
    let why = w
        .apply(
            &Command::Stance {
                target: target_at(&w, id, at),
                on: true,
            },
            Some(ada),
        )
        .unwrap_err();
    assert!(why.contains("hands hold"), "refused: {why}");
    assert!(w.stance_of(ada).is_none(), "the stance is unchanged");
    // Put the box down, take a tool in hand instead: the stance is taken.
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.apply(&Command::HandTool { tool: 0 }, Some(ada)).unwrap();
    assert!(
        w.carrying.get(&ada).is_some_and(|c| c.tool),
        "a tool in hand"
    );
    let at2 = aim_point(&w, id);
    w.apply(
        &Command::Stance {
            target: target_at(&w, id, at2),
            on: true,
        },
        Some(ada),
    )
    .unwrap();
    assert!(
        w.stance_of(ada).is_some(),
        "a tool in hand works at the bench"
    );
}

/// REVIEW #1 (fix round 1): a predicted entry the server refuses must re-tell
/// the current stance (`None` here), so the client's `stance_seq` bumps and
/// its predicted bench view is corrected away — instead of staying up with
/// no server stance behind it.
#[test]
fn a_refused_entry_retells_the_current_stance_so_the_prediction_is_corrected() {
    let (mut w, ada, id, at) = bench();
    let _ = at;
    // Ada steps well back: her shoulders are now beyond ARM of the top, so
    // the server refuses what a closer predicted avatar would have allowed.
    let (bp, bt) = {
        let s = &w.world.bodies[w.index(id).unwrap()].structure;
        (s.position[0], s.orientation[0])
    };
    let depth = bt * DVec3::Z;
    let far_feet = w.ground_under(bp - depth * 1.6);
    put(&mut w, ada, far_feet);
    wait(&mut w, ada, 30);
    let at2 = aim_point(&w, id);
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let shoulders = creeer_sim::reach::shoulders(centre, centre.normalize());
    assert!(
        (at2 - shoulders).length() > creeer_sim::reach::ARM,
        "staged beyond ARM: {} m",
        (at2 - shoulders).length()
    );
    let why = w
        .apply(
            &Command::Stance {
                target: target_at(&w, id, at2),
                on: true,
            },
            Some(ada),
        )
        .unwrap_err();
    assert!(why.contains("surface"), "refused for reach: {why}");
    assert!(w.stance_of(ada).is_none(), "no stance was taken");
    let told = w.take_stances();
    assert_eq!(
        told,
        vec![(ada, None)],
        "the refusal re-tells the current stance (None), bumping the client's seq"
    );
}

#[test]
fn stance_works_on_built_bench_unpromoted_slab_and_promoted_blank() {
    let (mut w, site) = crate::play::cog::cog_world(super::tests::terrain());
    let ada = w.avatar_of("ada");
    let c = site.slab_centre();
    let feet = w.ground_under(site.at(c.x, 0.0, -0.54));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 40);
    w.apply(&Command::HandTool { tool: 0 }, Some(ada)).unwrap();
    let held = w.carried(ada).expect("holding a tool");

    // (a) Built workbench structure (slatted top with hook batten).
    let bench_at = site.at(c.x - 0.24, 0.90, -0.20);
    w.apply(
        &Command::Stance {
            target: target_at(&w, site.bench, bench_at),
            on: true,
        },
        Some(ada),
    )
    .expect("built workbench top qualifies");
    assert_eq!(w.stance_of(ada).map(|s| s.body), Some(site.bench));
    w.apply(
        &Command::Stance {
            target: target_at(&w, site.bench, bench_at),
            on: false,
        },
        Some(ada),
    )
    .unwrap();
    assert_eq!(w.carried(ada), Some(held), "leaving keeps the held tool");

    // (b) Unpromoted loose wooden slab (Kind::Body / Shape::Box).
    assert!(
        !w.solids.bodies.contains_key(&site.slab),
        "slab not yet promoted"
    );
    let slab_pos = w.world.bodies[w.index(site.slab).unwrap()]
        .structure
        .position[0];
    let slab_at = slab_pos + site.up() * (crate::play::cog::CogSite::SLAB_THICK * 0.5);
    w.apply(
        &Command::Stance {
            target: target_at(&w, site.slab, slab_at),
            on: true,
        },
        Some(ada),
    )
    .expect("unpromoted loose slab qualifies");
    assert_eq!(w.stance_of(ada).map(|s| s.body), Some(site.slab));
    assert!(
        !w.solids.bodies.contains_key(&site.slab),
        "stance does not promote"
    );
    w.apply(
        &Command::Stance {
            target: target_at(&w, site.slab, slab_at),
            on: false,
        },
        Some(ada),
    )
    .unwrap();

    // (c) Promoted blank solid.
    w.prepare_workpiece(site.slab).unwrap();
    assert!(w.solids.bodies.contains_key(&site.slab), "slab promoted");
    w.apply(
        &Command::Stance {
            target: target_at(&w, site.slab, slab_at),
            on: true,
        },
        Some(ada),
    )
    .expect("promoted blank qualifies");
    assert_eq!(w.stance_of(ada).map(|s| s.body), Some(site.slab));
    assert_eq!(w.carried(ada), Some(held), "tool stays held throughout");
}
