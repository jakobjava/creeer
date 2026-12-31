//! Verification tests for the G3.3 raw-matter forge preview clearing:
//! zero initial overlaps, calm settling over 60 ticks, full player reach,
//! and pure raw-matter staging (no pre-registered hot sites or magic chambers).

use super::forge_preview::ForgeSite;
use super::tests::world;
use super::*;
use creeer_math::glam::DVec3;
use creeer_physics::world::shape::Shape;
use creeer_sim::items::{Form, Item, Piece};
use creeer_sim::reach;

fn item_aabb_pad(w: &ServerWorld, site: &ForgeSite, id: EntityId) -> (DVec3, DVec3) {
    let idx = w.index(id).expect("body exists");
    let body = &w.world.bodies[idx];
    let up = site.up();
    let project = |p: DVec3| {
        let d = p - site.ground;
        DVec3::new(d.dot(site.east), d.dot(up), d.dot(site.north))
    };
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for (node, shape) in &body.shapes {
        let pos = body.structure.position[*node];
        let turn = body.structure.orientation[*node];
        match shape {
            Shape::Sphere { radius } => {
                let c = project(pos);
                lo = lo.min(c - DVec3::splat(*radius));
                hi = hi.max(c + DVec3::splat(*radius));
            }
            Shape::Box { half } => {
                for sx in [-half.x, half.x] {
                    for sy in [-half.y, half.y] {
                        for sz in [-half.z, half.z] {
                            let p = project(pos + turn * DVec3::new(sx, sy, sz));
                            lo = lo.min(p);
                            hi = hi.max(p);
                        }
                    }
                }
            }
            Shape::Hull(hull) => {
                for v in hull.vertices() {
                    let p = project(pos + turn * *v);
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
        }
    }
    (lo, hi)
}

fn aabb_overlap_depth(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> DVec3 {
    (a.1.min(b.1) - a.0.max(b.0)).max(DVec3::ZERO)
}

fn staged_site() -> (ServerWorld, ForgeSite) {
    let mut w = world();
    let site = w.prepare_forge_preview();
    (w, site)
}

#[test]
fn forge_preview_stages_raw_matter_only_with_no_magic_boxes() {
    let (w, site) = staged_site();
    assert!(
        w.chambers.is_empty(),
        "no prebuilt bellows chambers at spawn"
    );
    assert!(
        w.hot.entries.iter().all(|e| e.site.sleeping()),
        "nothing burns at spawn"
    );
    assert_eq!(site.staged_items().len(), 25);
    for (label, id) in site.staged_items() {
        let idx = w
            .index(id)
            .unwrap_or_else(|| panic!("{label} missing from physics world"));
        let b = &w.world.bodies[idx];
        assert!(
            !b.structure.is_anchored(),
            "{label} must be a free raw physical body, never clamped/magic"
        );
        let has_matter = w.solids.bodies.contains_key(&id) || w.items.bodies.contains_key(&id);
        assert!(has_matter, "{label} carries real solid or item matter");
    }
}

#[test]
fn forge_preview_items_do_not_overlap_and_settle_calmly_for_60_ticks() {
    let (mut w, site) = staged_site();
    let items = site.staged_items();

    // Check pairwise world AABBs right after staging (skip tiny solver tolerance).
    let boxes: Vec<(&'static str, EntityId, (DVec3, DVec3))> = items
        .iter()
        .map(|&(name, id)| (name, id, item_aabb_pad(&w, &site, id)))
        .collect();
    for i in 0..boxes.len() {
        for j in (i + 1)..boxes.len() {
            // Charcoal heap / lumps sit on top of the clay hearth floor slab;
            // allow vertical resting contact (never horizontal burial).
            let d = aabb_overlap_depth(boxes[i].2, boxes[j].2);
            let min_pen = d.x.min(d.y).min(d.z);
            assert!(
                min_pen < 0.015,
                "staged items {} and {} overlap by {:?} m",
                boxes[i].0,
                boxes[j].0,
                d
            );
        }
    }

    let before: Vec<DVec3> = items
        .iter()
        .map(|&(_, id)| {
            w.world.bodies[w.index(id).expect("exists")]
                .structure
                .position[0]
        })
        .collect();

    for _ in 0..60 {
        w.step();
    }

    let up = site.up();
    for ((name, id), p0) in items.iter().zip(before) {
        let idx = w.index(*id).unwrap_or_else(|| panic!("{name} vanished"));
        let b = &w.world.bodies[idx];
        let p1 = b.structure.position[0];
        let drift = (p1 - p0).length();
        let speed = b.structure.velocity[0].length();
        assert!(
            p1.is_finite() && speed.is_finite(),
            "{name} went non-finite"
        );
        assert!(
            drift < 0.12,
            "{name} drifted {drift:.4} m during 60 settle ticks"
        );
        assert!(
            speed < 0.25,
            "{name} still moving at {speed:.4} m/s after 60 settle ticks"
        );
        let rel_h = (p1 - site.ground).dot(up);
        assert!(
            rel_h > -0.05 && rel_h < 0.50,
            "{name} left pad height band: {rel_h:.3} m"
        );
    }
}

#[test]
fn forge_preview_every_item_is_within_player_reach() {
    let (mut w, site) = staged_site();
    let ada = w.avatar_of("forge_player");
    for _ in 0..10 {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
    let ada_idx = w.index(ada).expect("avatar");
    let centre = w.world.bodies[ada_idx].structure.position[0];
    let up = centre.normalize();
    let hands = reach::hands(centre, up);

    for (name, id) in site.staged_items() {
        let idx = w.index(id).unwrap_or_else(|| panic!("{name} missing"));
        let pos = w.world.bodies[idx].structure.position[0];
        let dist = (pos - hands).length();
        assert!(
            reach::within(centre, up, pos),
            "{name} at {dist:.2} m from hands exceeds REACH ({:.2} m)",
            reach::REACH
        );
    }
}

#[test]
fn forge_preview_vessels_and_pad_items_stay_live_bodies_for_180_ticks() {
    let (mut w, site) = staged_site();
    for _ in 0..180 {
        w.step();
    }
    assert!(
        w.items.laid.is_empty(),
        "no pad-supported or hollow forge item should be swept into laid scenery after 180 ticks"
    );
    let up = site.up();
    for (name, id) in site.staged_items() {
        let idx = w
            .index(id)
            .unwrap_or_else(|| panic!("{name} was swept out of world.bodies after 180 ticks"));
        let b = &w.world.bodies[idx];
        let rel_h = (b.structure.position[0] - site.ground).dot(up);
        assert!(
            rel_h > -0.05 && rel_h < 0.50,
            "{name} left pad height band after 180 ticks: {rel_h:.3} m"
        );
        let has_matter = w.solids.bodies.contains_key(&id) || w.items.bodies.contains_key(&id);
        assert!(has_matter, "{name} retained its physical matter record");
    }
}

#[test]
fn bare_terrain_debris_still_lays_while_hollow_vessel_stays_live_body() {
    let mut w = world();
    let up = w.spawn.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let pebble = Item::Piece(
        Piece::solid(
            "chert",
            2650.0,
            Form::Lump {
                size: DVec3::new(0.06, 0.04, 0.05),
            },
        ),
        Vec::new(),
    );
    let mut vessel_piece = Piece::solid(
        "fired_clay",
        1900.0,
        Form::Block {
            size: DVec3::splat(0.09),
        },
    );
    vessel_piece.wall = 0.008;
    let vessel = Item::Piece(vessel_piece, Vec::new());
    let pebble_at = w.ground_under(w.spawn + east * 8.0) + up * 0.021;
    let vessel_at = w.ground_under(w.spawn + north * 8.0) + up * 0.046;
    let pebble_id = w.add_item(pebble, pebble_at, false);
    let vessel_id = w.add_item(vessel, vessel_at, false);
    for _ in 0..300 {
        w.step();
    }
    assert!(
        w.index(pebble_id).is_none() && !w.items.bodies.contains_key(&pebble_id),
        "small solid debris on bare terrain should be swept into laid scenery once asleep"
    );
    assert_eq!(w.items.laid.len(), 1, "pebble appears in laid scenery");
    assert!(
        w.index(vessel_id).is_some() && w.items.bodies.contains_key(&vessel_id),
        "hollow vessel on bare terrain must remain a live physical body"
    );
}

/// (Told with no colour, the heap was drawn as a sawn timber: the user could not find it.)
#[test]
fn the_charcoal_heap_is_told_black() {
    let (w, site) = staged_site();
    let colour = w.item_colour(site.charcoal_bed).expect("a colour");
    assert!(colour.iter().all(|c| *c < 64), "{colour:?}");
}
