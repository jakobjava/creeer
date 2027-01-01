//! Making by hand in the world (G1.6d, ADR-0030): a hammerstone's blow knaps a chert core lying
//! before the player (a flake beside it, no mass lost), bark is stripped into a pocket, a head is
//! bound to the haft in the hands, and a made axe whose binding a blow overcomes comes apart.

use super::tests::world;
use super::*;
use creeer_net::message::Target;
use creeer_sim::items::{Form, Item, Piece};

pub(super) fn wait(w: &mut ServerWorld, ada: EntityId, n: u32) {
    for _ in 0..n {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
}

fn centre(w: &ServerWorld, id: EntityId) -> DVec3 {
    w.world.bodies[w.index(id).unwrap()].structure.position[0]
}

/// Ada standing, and a point on the ground `metres` before her (east).
pub(super) fn ada() -> (ServerWorld, EntityId, DVec3) {
    let mut w = world();
    w.creative = false;
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let at = centre(&w, ada);
    let up = character::plumb(&w.world, at);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    (w, ada, east)
}

pub(super) fn lump(material: &str, density: f64, size: DVec3) -> Item {
    Item::Piece(
        Piece::solid(material, density, Form::Lump { size }),
        Vec::new(),
    )
}

/// Puts `item` on the ground 0.9 m east of ada, settled; its id.
pub(super) fn put_down(w: &mut ServerWorld, ada: EntityId, east: DVec3, item: Item) -> EntityId {
    put_at(w, ada, east * 0.9, item)
}

/// Puts `item` on the ground `off` from ada, settled; its id.
pub(super) fn put_at(w: &mut ServerWorld, ada: EntityId, off: DVec3, item: Item) -> EntityId {
    let at = centre(w, ada);
    let up = character::plumb(&w.world, at);
    let id = w.add_item(item, w.ground_under(at + off) + up * 0.1, true);
    wait(w, ada, 60);
    id
}

/// The top of item body `id` as seen now.
pub(super) fn aim(w: &ServerWorld, id: EntityId) -> Target {
    let body = &w.world.bodies[w.index(id).unwrap()];
    let c = centre(w, id);
    let up = character::plumb(&w.world, c);
    let half = body.shapes[0].1.extent(body.structure.orientation[0], up);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Target {
        body: Some(id),
        at: c + up * half,
        seen,
    }
}

/// The mass of every item there is: bodies, solids, laid and pockets.
pub(super) fn items_mass(w: &ServerWorld, ada: EntityId) -> f64 {
    let laid: f64 = w.items.laid.values().map(|(i, ..)| i.mass()).sum();
    let solids: f64 = w.solids.bodies.values().map(|s| s.mass()).sum();
    w.items.bodies.values().map(Item::mass).sum::<f64>() + laid + solids + w.load(ada)
}

/// The thin `material` solid a blow took off, if any: its id and its
/// extents, longest first (a flake is a third as thick as long).
pub(super) fn thin_solid(
    w: &ServerWorld,
    material: &str,
    excluding: EntityId,
) -> Option<(EntityId, [f64; 3])> {
    w.solids
        .bodies
        .iter()
        .filter(|(id, s)| **id != excluding && s.material == material)
        .filter_map(|(id, s)| {
            let (lo, hi) = s.bounds()?;
            let mut e = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z];
            e.sort_by(|a, b| b.total_cmp(a));
            (e[2] < 0.35 * e[0]).then_some((*id, e))
        })
        .next()
}

/// The edge of solid `id` as a piece (its shape's edge, if any).
pub(super) fn solid_edge(w: &ServerWorld, id: EntityId) -> Option<creeer_sim::items::Edge> {
    match w.solid_piece(id)? {
        Item::Piece(p, _) => p.edge,
        _ => None,
    }
}

/// Ada strikes `id` with what her hands hold, and the blow falls.
pub(super) fn strike(w: &mut ServerWorld, ada: EntityId, id: EntityId) {
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let target = aim(w, id);
    w.apply(
        &Command::Strike {
            target,
            started: now,
        },
        Some(ada),
    )
    .unwrap();
    wait(w, ada, 70);
}

/// Aim point on held `held` whose strike grazes along it, at `radius` (GS-14):
/// station `along` (m) along the piece, facet turned `turn` about its long axis.
pub(super) fn graze_target_along(
    w: &ServerWorld,
    ada: EntityId,
    held: EntityId,
    radius: f64,
    along: f64,
    turn: f64,
) -> Target {
    let c = centre(w, held);
    let ac = centre(w, ada);
    let up = character::plumb(&w.world, c);
    let orient = w.world.bodies[w.index(held).unwrap()].structure.orientation[0]; // rod x, solid stem z
    let local = if w.solids.bodies.contains_key(&held) {
        DVec3::Z
    } else {
        DVec3::X
    };
    let axis = (orient * local).normalize();
    let shoulders = creeer_sim::reach::shoulders(ac, up);
    let r0 = (c - shoulders).normalize();
    let side = r0.cross(up).normalize();
    let mut way = side.cross(r0);
    if way.dot(up) > 0.0 {
        way = -way;
    }
    // Surface point whose radial is square to the way (turned by `turn`).
    let turned = creeer_math::glam::DQuat::from_axis_angle(axis, turn);
    let normal = (turned * way.cross(axis).normalize()).normalize();
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Target {
        body: Some(held),
        at: c + normal * radius + axis * along,
        seen,
    }
}

/// Ada graze-strikes held `held` along its length (GS-14's peel blow).
pub(super) fn graze_strike(w: &mut ServerWorld, ada: EntityId, held: EntityId, radius: f64) {
    assert!(
        graze_strike_at(w, ada, held, radius, 0.0, 0.0),
        "the fixed-station graze must strike (not be refused)"
    );
}

/// [`graze_strike`] at station `along`, facet `turn`; false if refused.
pub(super) fn graze_strike_at(
    w: &mut ServerWorld,
    ada: EntityId,
    held: EntityId,
    radius: f64,
    along: f64,
    turn: f64,
) -> bool {
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let target = graze_target_along(w, ada, held, radius, along, turn);
    let struck = w
        .apply(
            &Command::Strike {
                target,
                started: now,
            },
            Some(ada),
        )
        .is_ok();
    wait(w, ada, 300);
    struck
}

/// The bast mass (kg) of material `bast` laid on the ground.
pub(super) fn laid_bast_mass(w: &ServerWorld, bast: &str) -> f64 {
    w.items
        .laid
        .values()
        .filter_map(|(item, _, _)| match item {
            Item::Piece(p, _) if p.material == bast => Some(p.mass()),
            _ => None,
        })
        .sum()
}

#[test]
fn a_hammerstones_blow_takes_a_flake_off_a_chert_core_and_loses_no_mass() {
    let (mut w, ada, east) = ada();
    let core = put_down(
        &mut w,
        ada,
        east,
        lump("chert", 2580.0, DVec3::new(0.14, 0.10, 0.06)),
    );
    let hammer = lump("basalt", 2900.0, DVec3::new(0.10, 0.08, 0.06));
    w.put_in_hands(ada, hammer).unwrap();
    wait(&mut w, ada, 60);
    // Conservation is against the struck stone itself (LAWS 3): the piece
    // laying there before the blow, mass as a piece. Promotion to a solid
    // is the same matter re-shown, not new matter.
    let struck = w.items.bodies[&core].mass();
    strike(&mut w, ada, core);
    assert!(w.index(core).is_some(), "the core survives the blow");
    assert!(w.solids.bodies.contains_key(&core), "as a solid now");
    let (flake_id, ext) = thin_solid(&w, "chert", core).expect("a flake solid");
    assert!((0.02..=0.07).contains(&ext[0]), "a flake {} m long", ext[0]);
    let flake_mass = w.solids.bodies[&flake_id].mass();
    assert!(
        (0.001..=0.100).contains(&flake_mass),
        "a flake of {flake_mass} kg"
    );
    let kept = w.solids.bodies[&core].mass() + flake_mass;
    assert!(
        (kept - struck).abs() < 1e-9,
        "flake + core kept: {kept} against struck {struck} (diff {:.3} kg)",
        kept - struck
    );
    // Both keep an edge as pieces: the flake keen, the core steep.
    let keen = solid_edge(&w, flake_id).expect("the flake's edge");
    assert!(
        (keen.angle - creeer_sim::making::FLAKE_ANGLE).abs() < 1e-12,
        "a flake edge of {} rad",
        keen.angle
    );
    let steep = solid_edge(&w, core).expect("the core's edge");
    assert!(
        (steep.angle - creeer_sim::making::CORE_ANGLE).abs() < 1e-12,
        "a core edge of {} rad",
        steep.angle
    );
}

#[test]
fn a_made_axe_whose_binding_gives_comes_apart() {
    let (mut w, ada, east) = ada();
    let crate_ = put_at(
        &mut w,
        ada,
        east * 1.5,
        lump("granite", 2650.0, DVec3::new(0.35, 0.25, 0.2)),
    );
    let haft = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.015,
            length: 0.6,
        },
    );
    let head = Piece::solid(
        "chert",
        2580.0,
        Form::Lump {
            size: DVec3::new(0.12, 0.07, 0.03),
        },
    );
    let binding = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.9, 0.02, 0.0015),
        },
    );
    let mut made = creeer_sim::making::bind(haft, head, binding, 20e6, 0.4).unwrap();
    made.hold = 1.0; // As good as unbound.
    let parts = made.parts.len() + made.bindings.len();
    w.put_in_hands(ada, Item::Made(Box::new(made))).unwrap();
    wait(&mut w, ada, 60);
    // Against the crate as struck (a lump piece): promoting it to a solid
    // on the blow must not re-measure it.
    let total = items_mass(&w, ada);
    strike(&mut w, ada, crate_);
    assert!(w.carried(ada).is_none(), "it fell apart in the hands");
    assert!(!w.items.bodies.values().any(|i| matches!(i, Item::Made(_))));
    // (The granite crumbled a little too, beside it.)
    assert!(w.items.laid.len() >= parts, "its pieces lie there");
    assert!((items_mass(&w, ada) - total).abs() < 1e-9 * total);
}

#[test]
fn a_flake_left_by_a_blow_binds_onto_a_stick_by_a_fastening_contact() {
    // GS-14: the flake is bound by aiming at it and fastening with a lashing
    // (bast mass from the pockets winds it on in the timed queue).
    let (mut w, ada, east) = ada();
    // A flake knapped off a chert core: it lies on the ground (laid, not a body).
    let core = put_down(
        &mut w,
        ada,
        east,
        lump("chert", 2580.0, DVec3::new(0.14, 0.10, 0.06)),
    );
    let hammer = lump("basalt", 2900.0, DVec3::new(0.10, 0.08, 0.06));
    w.put_in_hands(ada, hammer).unwrap();
    wait(&mut w, ada, 60);
    strike(&mut w, ada, core);
    let (flake, _) = thin_solid(&w, "chert", core).expect("a flake solid lies there");
    // A stick in the hands, a strip lying beside.
    w.apply(&Command::Drop, Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    let stick = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.015,
            length: 0.6,
        },
    );
    w.put_in_hands(ada, Item::Piece(stick, Vec::new())).unwrap();
    let strip = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.9, 0.03, 0.0015),
        },
    );
    let at = centre(&w, ada);
    let strip = w.lay(
        Item::Piece(strip, Vec::new()),
        at + east * 0.6,
        creeer_math::glam::DQuat::IDENTITY,
    );
    wait(&mut w, ada, 30);
    // Aiming at the lying strip with no bast in the pockets winds nothing:
    // refused naming the law fact (the bast is elsewhere), not a kind.
    let strip_at = w.items.laid[&strip].1;
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    let why = w
        .apply(
            &Command::Fasten {
                target: Target {
                    body: None,
                    at: strip_at,
                    seen,
                },
                fastener: "bast_lashing".into(),
            },
            Some(ada),
        )
        .unwrap_err();
    assert!(why.contains("bast"), "{why}");
    // Pick the strip up into a pocket, then fasten the flake with it.
    w.apply(
        &Command::Pick {
            loose: strip,
            pocket: true,
        },
        Some(ada),
    )
    .unwrap();
    wait(&mut w, ada, 30);
    let total = items_mass(&w, ada);
    w.apply(
        &Command::Fasten {
            target: aim(&w, flake),
            fastener: "bast_lashing".into(),
        },
        Some(ada),
    )
    .unwrap();
    wait(&mut w, ada, 600);
    let held = w.carried(ada).expect("the tool in hand");
    assert!(matches!(w.items.bodies[&held], Item::Made(_)));
    assert!(!w.solids.bodies.contains_key(&flake), "the flake is bound");
    assert!(
        !w.items.laid.contains_key(&strip),
        "the strip is the binding"
    );
    assert!((items_mass(&w, ada) - total).abs() < 1e-9 * total);
    let notes = w.take_notes();
    assert!(
        notes.iter().any(|(_, n)| n.contains("bound fast")),
        "{notes:?}"
    );
    assert!(
        w.drawn_parts(held).is_some_and(|p| p.len() == 2),
        "drawn as a haft and a head"
    );
    assert!(w.inventory(ada).hands.is_some_and(|h| h.word == "tool"));
}
