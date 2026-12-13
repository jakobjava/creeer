//! Tools are items (W3-4, plan T1/T3/T4/T5/T6): a catalogue tool spawned by hand
//! behaves through player actions exactly as a made one does — same cut bands,
//! worn like a made head, never vanishing, its head the only striker, its swing
//! locked at its start.

use super::made_tools_tests::made_axe;
use super::tests::world;
use super::trees_tests::{put, wait};
use super::*;
use creeer_net::message::Target;
use creeer_sim::items::Item;
use creeer_sim::solid::{SolidBase, SolidBody, StemRing};
use creeer_sim::strike;

/// Ada standing by a fresh 30 cm spruce log (a stem solid on the ground), axe in hand.
pub(super) fn log_and_ada() -> (ServerWorld, EntityId, EntityId, DVec3, DVec3) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet + north * 0.85);
    wait(&mut w, ada, 30);
    let solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: creeer_sim::solid::STEM_GEN,
        },
        "spruce_green",
        // A heavy log (10x spruce density in the fixture only): a blow's impulse
        // would otherwise roll a real-weight log out of reach between strikes.
        // The cut law reads the material, not this density.
        8000.0,
        Some(DVec3::Z),
    );
    // The stem (its local +Z) laid along east, resting on the ground north of her.
    let centre = feet + north * 1.2 + up * 0.15;
    let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, east);
    let body = super::solids::body_for_solid(&solid, centre, turn, w.items.densities.as_ref())
        .expect("log body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    (w, ada, id, centre + up * 0.15, -up)
}

/// One player Strike at `at` (on `body`, or the ground when none), waited out
/// past its blow (review minor 6: the proofs go through the player's action,
/// not internal call sites).
/// The steel catalogue axe (`tools.ron`'s third recipe), made as a real item and put in Ada's
/// hands: what key 3 handed before it handed a stone axe (the user, 2026-12-11).
pub(super) fn steel_axe(w: &mut ServerWorld, ada: EntityId) {
    let densities = w.items.densities.as_ref().expect("materials");
    let item = w.tools[2].item(densities).expect("the steel axe");
    w.put_in_hands(ada, item).expect("in hand");
}

/// Key 3 on a creative server hands a stone axe made as a player makes it: a chert flake with
/// knapping's edge, split-hafted in green spruce and bound with bast (the user, 2026-12-11:
/// "a stone tool like i would make"), as strong as the one `bind` makes.
#[test]
fn key_three_hands_a_bound_stone_axe() {
    let (mut w, ada, _id, _at, _way) = log_and_ada();
    w.apply(&Command::HandTool { tool: 2 }, Some(ada)).unwrap();
    let axe = w.carried(ada).expect("the axe in hand");
    let Item::Made(made) = &w.items.bodies[&axe] else {
        panic!("a made tool");
    };
    let by_hand = made_axe();
    let head = w.items.bodies[&axe].head().expect("a head");
    assert_eq!(head.material, "chert");
    assert!(head.edge.is_some(), "knapping's edge");
    assert!(
        (made.hold - by_hand.hold).abs() < 0.05 * by_hand.hold,
        "it holds {} N, a hand-bound one {} N",
        made.hold,
        by_hand.hold
    );
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.creative = false;
    assert!(
        w.apply(&Command::HandTool { tool: 2 }, Some(ada)).is_err(),
        "survival makes its own"
    );
}

pub(super) fn strike_once(w: &mut ServerWorld, ada: EntityId, body: Option<EntityId>, at: DVec3) {
    let swing = held_swing(w, ada);
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::Strike {
            target: Target {
                body,
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    )
    .unwrap();
    #[allow(clippy::cast_possible_truncation)]
    let due = (swing.to_blow() / DT).round() as u64;
    wait(w, ada, due + 2);
}

/// The swing of what ada holds, by the shared law from its pieces.
pub(super) fn held_swing(w: &ServerWorld, ada: EntityId) -> strike::Swing {
    let held = w
        .carried(ada)
        .and_then(|c| w.items.bodies.get(&c))
        .and_then(Item::swinging)
        .expect("a tool in hand");
    strike::swing_of(held.mass, held.gyration, held.carry, held.strike)
}

#[test]
fn a_spawned_axe_and_a_made_axe_cut_a_log_the_same() {
    // T1: at this staging the steel blow grazes the log top and peels the
    // spruce bark to its law thickness (8 mm, measured along the surface
    // normal below; ADR-0048's 10–20 mm square-blow notch band is pinned
    // in the sim sizing suite, where the blow is square by construction),
    // and removes its patch-geometry share (~2x) more per blow than a
    // bound chert axe from the mirrored stance (below).
    let (mut w, ada, id, at, _way) = log_and_ada();
    steel_axe(&mut w, ada);
    wait(&mut w, ada, 30);
    let steel_energy = held_swing(&w, ada).energy;
    let before = w.solids.bodies[&id].volume();
    strike_once(&mut w, ada, Some(id), at);
    let steel_vol = before - w.solids.bodies[&id].volume();
    // Bite inset along the surface normal at the struck station, against
    // an uncut reference stem cast on the same ray (the facet apothem
    // cancels). The former measurement cast along the swing's way: at
    // this grazing staging that projects a peel's true inset by
    // 1/|aim·normal| (25 mm along the way for the law's 8 mm bark), so
    // the band it checked was the projection, not the bite.
    let depth = {
        let solid = &w.solids.bodies[&id];
        let uncut = SolidBody::from_base(
            SolidBase::CurvedStem {
                rings: vec![
                    StemRing {
                        center: DVec3::new(0.0, 0.0, -0.6),
                        radius: 0.15,
                    },
                    StemRing {
                        center: DVec3::new(0.0, 0.0, 0.6),
                        radius: 0.15,
                    },
                ],
                sides: 12,
                bark: true,
                r#gen: creeer_sim::solid::STEM_GEN,
            },
            "spruce_green",
            8000.0,
            Some(DVec3::Z),
        );
        let feet = w.ground_under(w.spawn());
        let up = feet.normalize();
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, east);
        let inv = turn.conjugate();
        let surf_local = inv * (up * 0.15);
        let radial = surf_local.normalize();
        let origin = surf_local + radial * 1.0;
        let hit = solid
            .raycast(origin, -radial, 3.0)
            .expect("the bitten face");
        let reference = uncut.raycast(origin, -radial, 3.0).expect("the uncut face");
        (reference.point - hit.point).dot(radial)
    };
    println!(
        "spawned steel axe: {steel_energy:.0} J, removed {steel_vol:.3e} m³, depth {depth:.3} m"
    );
    // The blow grazes and peels ("peeled bark"): inset = spruce's law
    // bark thickness, 8 mm, ±2 mm for the facet the cast crosses.
    assert!(
        (0.006..=0.010).contains(&depth),
        "peel inset {depth} m outside spruce bark 8 mm +- facet tolerance"
    );
    // The bound chert axe on a fresh log, put in the hands instead.
    w.apply(&Command::Drop, Some(ada)).unwrap();
    // Stand by the fresh log exactly as by the first (0.35 m from its
    // axis, axe down for the teleport): the equivalence is the tool's,
    // not the stance's — from this stance the steel blow grazes and
    // peels, and the made axe must do the same work from it.
    {
        let feet = w.ground_under(w.spawn());
        let up = feet.normalize();
        let (_east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        let spot = w.ground_under(feet - north * 1.55);
        put(&mut w, ada, spot);
        wait(&mut w, ada, 30);
    }
    w.put_in_hands(ada, Item::Made(Box::new(made_axe())))
        .expect("in the hands");
    // A full swing cycle from the steel blow before the stone one may begin.
    wait(&mut w, ada, 150);
    // A fresh log beside the first:
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let fresh = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: creeer_sim::solid::STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let centre2 = feet - north * 1.2 + up * 0.15;
    let body2 = super::solids::body_for_solid(
        &fresh,
        centre2,
        creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, east),
        w.items.densities.as_ref(),
    )
    .expect("log body");
    let id2 = w.add_body(body2, None);
    w.solids.bodies.insert(id2, fresh);
    wait(&mut w, ada, 30);
    let stone_energy = held_swing(&w, ada).energy;
    let before2 = w.solids.bodies[&id2].volume();
    strike_once(&mut w, ada, Some(id2), centre2 + up * 0.15);
    let stone_vol = before2 - w.solids.bodies[&id2].volume();
    let ratio = steel_vol / stone_vol;
    println!("made chert axe: {stone_energy:.0} J, removed {stone_vol:.3e} m³, ratio {ratio:.2}");
    // Both blows graze and peel the same law layer (8 mm spruce bark)
    // from the mirrored stance, so per-blow volume is patch geometry,
    // not energy scaling: patch radius (edge x1.6, clamped [0.10, 0.28] m)
    // is 0.144 m for the catalogue 90 mm edge and the 0.10 m floor for
    // the made flake's 50 mm edge — area ratio ~2x (measured 1.89 with
    // facet targeting). The floor 1.5 covers that targeting variance;
    // the ceiling keeps the former open-ended spread guard (ADR-0048's
    // measured table; Saraydar & Shimada's "over 6x" is open-ended).
    assert!(
        (1.5..=8.5).contains(&ratio),
        "steel/stone per-blow ratio {ratio} outside the measured spread"
    );
}

#[test]
fn a_spawned_tool_wears_and_comes_apart_like_a_made_one() {
    // T3: a spawned axe's head wears (Archard, in apply_contact) and its edge
    // blunts per dig::worn_tip, exactly as a made tool's does through the same
    // wear_head path. (Was: catalogue tools never wore.)
    let (mut w, ada, id, _at, _way) = log_and_ada();
    steel_axe(&mut w, ada);
    wait(&mut w, ada, 30);
    let axe = w.carried(ada).expect("the axe in hand");
    let head_of = |w: &ServerWorld| w.items.bodies[&axe].head().expect("head").clone();
    let before = head_of(&w);
    let edge_before = before.edge.expect("a ground edge");
    // Through real Strikes (a swing cycle apart): the wear is a real blow's.
    // (A forged eye's 50 kN does not tear on wood blows — peak binding loads
    // there are ~1 kN — so the break below drives the same binding_bears path
    // a made tool's torn lashing takes in `making_tests`.)
    // Each blow rolls the log a little downhill: stand beside it as it lies
    // now (re-taking the axe if the teleport tore her grip on it), and aim at
    // its top surface as it lies now, until the edge has measurably blunted.
    for _ in 0..25 {
        let (pos, orient) = {
            let st = &w.world.bodies[w.index(id).unwrap()].structure;
            (st.position[0], st.orientation[0])
        };
        let up = pos.normalize();
        let (_east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        let feet = w.ground_under(pos - north * 1.0);
        put(&mut w, ada, feet);
        // Chock the log (the buck tests' terrain does this): a smooth cylinder
        // on this slope rolls away between blows.
        {
            let idx = w.index(id).unwrap();
            let st = &mut w.world.bodies[idx].structure;
            st.velocity[0] = DVec3::ZERO;
            st.angular_velocity[0] = DVec3::ZERO;
        }
        wait(&mut w, ada, 10);
        if w.carried(ada) != Some(axe)
            && let Some(item) = w.remove_item(axe)
        {
            w.put_in_hands(ada, item).ok();
            wait(&mut w, ada, 10);
        }
        let up_local = orient.conjugate() * up;
        let Some(hit) = w.solids.bodies[&id].raycast(up_local * 1.0, -up_local, 3.0) else {
            break;
        };
        let at = pos + orient * hit.point;
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        let swung = w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(id),
                    at,
                    seen: now,
                },
                started: now,
            },
            Some(ada),
        );
        if swung.is_err() {
            break;
        }
        wait(&mut w, ada, 130);
        if head_of(&w)
            .edge
            .is_some_and(|e| e.radius > edge_before.radius)
        {
            break;
        }
    }
    let after = head_of(&w);
    let edge_after = after.edge.expect("a ground edge");
    println!(
        "wear {:.2e} -> {:.2e}, edge radius {:.1} µm -> {:.1} µm",
        before.wear,
        after.wear,
        edge_before.radius * 1e6,
        edge_after.radius * 1e6
    );
    assert!(after.wear > before.wear, "the head wore");
    assert!(
        edge_after.radius > edge_before.radius,
        "the edge blunted: {} -> {}",
        edge_before.radius,
        edge_after.radius
    );
    // Its binding is the item's own (the forged eye of its recipe build), and it
    // gives like a made tool's when a blow's force overcomes it: the head comes
    // off onto the ground, nothing vanishes.
    let (hold, share) = {
        let Item::Made(made) = &w.items.bodies[&axe] else {
            panic!("still a made tool");
        };
        assert!((made.hold - 50_000.0).abs() < 1e-9, "hold {}", made.hold);
        (made.hold, creeer_sim::making::binding_share(made))
    };
    w.binding_bears(ada, axe, hold / share * 2.0);
    assert!(w.carried(ada).is_none(), "the binding gave");
    assert!(
        w.items
            .laid
            .values()
            .any(|(i, ..)| i.mass() > 1.0
                && i.head().is_some_and(|h| h.material == "steel_hardened")),
        "the head lies where it came off"
    );
}

#[test]
fn a_spawned_tool_does_not_vanish_and_round_trips_a_save() {
    // T4: spawn-and-take in creative, refused in survival; Drop leaves the item
    // in the world at its recipe's mass, a Grab takes it again, and a save/load
    // keeps it as an ordinary item.
    let (mut w, ada, _id, _at, _way) = log_and_ada();
    steel_axe(&mut w, ada);
    wait(&mut w, ada, 30);
    let axe = w.carried(ada).expect("the axe in hand");
    let mass = w.items.bodies[&axe].mass();
    assert!((mass - 2.1).abs() < 1e-9, "recipe mass {mass}");
    w.apply(&Command::Drop, Some(ada)).unwrap();
    assert!(w.carried(ada).is_none());
    assert!(w.index(axe).is_some(), "the axe lies in the world");
    assert!(
        (w.items.bodies[&axe].mass() - 2.1).abs() < 1e-9,
        "its mass on the ground"
    );
    // Taken up again by a grab at where it lies.
    let at = w.world.bodies[w.index(axe).unwrap()].structure.position[0];
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    w.apply(
        &Command::Grab(Target {
            body: Some(axe),
            at,
            seen,
        }),
        Some(ada),
    )
    .unwrap();
    assert_eq!(w.carried(ada), Some(axe));
    // A save and load keeps it (ordinary ITEM codec, no catalogue state).
    w.apply(&Command::Drop, Some(ada)).unwrap();
    let bytes = w.to_save().to_bytes();
    let mut loaded = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&bytes).unwrap(),
        super::tests::terrain(),
    );
    let ada = loaded.avatar_of("ada");
    wait(&mut loaded, ada, 5);
    let kept: Vec<f64> = loaded
        .items
        .bodies
        .values()
        .map(Item::mass)
        .filter(|m| (*m - 2.1).abs() < 1e-6)
        .collect();
    assert_eq!(kept.len(), 1, "the spawned axe survived the save: {kept:?}");
}
