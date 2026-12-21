//! Verification tests for the G3.3 mechanical sawmill & drivetrain clearing:
//! real anchored timber frame, meshed spur gears + belt drive + steel circular sawblade,
//! zero overlapping free bodies, calm settling over 60 ticks, full player reach,
//! and real cranking spinning the saw to cut staged spruce stock conserving mass.

use super::mech_saw_tests::{dust_mass, set_velocity, solids_mass};
use super::sawmill_preview::{SAW_RADIUS, SawmillSite, TABLE_TOP_Y};
use super::tests::world;
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::MechCommand;
use creeer_physics::world::shape::Shape;
use creeer_sim::reach;

fn body_aabb_pad(w: &ServerWorld, site: &SawmillSite, id: EntityId) -> (DVec3, DVec3) {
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

fn staged_site() -> (ServerWorld, SawmillSite) {
    let mut w = world();
    let site = w.prepare_sawmill_preview();
    (w, site)
}

#[test]
fn sawmill_preview_stages_real_drivetrain_and_settles_calmly() {
    let (mut w, site) = staged_site();
    let view = w.mech_view();
    assert_eq!(
        view.parts.len(),
        9,
        "3 axles + crank + 2 gears + 2 pulleys + saw"
    );
    assert_eq!(
        view.belts.len(),
        1,
        "1 leather belt connecting mid shaft to saw arbor"
    );

    let saw = view
        .parts
        .iter()
        .find(|p| p.id == site.saw_id)
        .expect("saw");
    let saw_top = (saw.pos - site.ground).dot(site.up()) + SAW_RADIUS;
    assert!(
        saw_top > TABLE_TOP_Y + 0.08,
        "saw blade protrudes cleanly above table top ({saw_top:.3} vs {TABLE_TOP_Y:.3} m)"
    );

    for &fid in &site.frame_parts {
        let idx = w.index(fid).expect("frame part exists");
        assert!(
            w.world.bodies[idx].structure.is_anchored(),
            "timber frame member must be anchored"
        );
    }

    let free = site.free_items();
    assert_eq!(free.len(), 7);
    let free_boxes: Vec<_> = free
        .iter()
        .map(|&(name, id)| (name, id, body_aabb_pad(&w, &site, id)))
        .collect();
    for i in 0..free_boxes.len() {
        for j in (i + 1)..free_boxes.len() {
            let d = aabb_overlap_depth(free_boxes[i].2, free_boxes[j].2);
            let min_pen = d.x.min(d.y).min(d.z);
            assert!(
                min_pen < 0.015,
                "free items {} and {} overlap by {:?} m",
                free_boxes[i].0,
                free_boxes[j].0,
                d
            );
        }
    }
    let frame_boxes: Vec<_> = site
        .frame_parts
        .iter()
        .map(|&id| body_aabb_pad(&w, &site, id))
        .collect();
    for &(name, _, box_f) in &free_boxes {
        for (fi, &box_t) in frame_boxes.iter().enumerate() {
            let d = aabb_overlap_depth(box_f, box_t);
            let min_pen = d.x.min(d.y).min(d.z);
            assert!(
                min_pen < 0.015,
                "free item {name} overlaps frame member {fi} by {:?} m",
                d
            );
        }
    }

    let before: Vec<DVec3> = free
        .iter()
        .map(|&(_, id)| {
            w.world.bodies[w.index(id).expect("exists")]
                .structure
                .position[0]
        })
        .collect();

    let ada = w.avatar_of("sawmill_player");
    for _ in 0..60 {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }

    let up = site.up();
    for ((name, id), p0) in free.iter().zip(before) {
        let idx = w.index(*id).unwrap_or_else(|| panic!("{name} vanished"));
        let b = &w.world.bodies[idx];
        let p1 = b.structure.position[0];
        let drift = (p1 - p0).length();
        let speed = b.structure.velocity[0].length();
        assert!(p1.is_finite() && speed.is_finite(), "{name} non-finite");
        assert!(drift < 0.12, "{name} drifted {drift:.4} m in 60 ticks");
        assert!(
            speed < 0.25,
            "{name} moving at {speed:.4} m/s after 60 ticks"
        );
        let rel_h = (p1 - site.ground).dot(up);
        assert!(
            rel_h > -0.05 && rel_h < 0.45,
            "{name} left pad height band: {rel_h:.3} m"
        );
    }

    // Player reach check: crank, sawblade, and every free stock piece & tool.
    let centre = w.world.bodies[w.index(ada).expect("avatar")]
        .structure
        .position[0];
    let p_up = centre.normalize();
    let hands = reach::hands(centre, p_up);
    let crank_pos = view
        .parts
        .iter()
        .find(|p| p.id == site.crank_id)
        .unwrap()
        .pos;
    assert!(
        reach::within(centre, p_up, crank_pos),
        "crank at {:.2} m exceeds REACH ({:.2} m)",
        (crank_pos - hands).length(),
        reach::REACH
    );
    assert!(
        reach::within(centre, p_up, site.saw_centre()),
        "saw blade at {:.2} m exceeds REACH ({:.2} m)",
        (site.saw_centre() - hands).length(),
        reach::REACH
    );
    for (name, id) in free {
        let pos = w.world.bodies[w.index(id).expect("exists")]
            .structure
            .position[0];
        assert!(
            reach::within(centre, p_up, pos),
            "{name} at {:.2} m from hands exceeds REACH ({:.2} m)",
            (pos - hands).length(),
            reach::REACH
        );
    }
}

#[test]
fn sawmill_preview_cranking_spins_the_saw_and_cuts_stock_conserving_mass() {
    let (mut w, site) = staged_site();
    let ada = w.avatar_of("sawmill_operator");
    let before_solids = solids_mass(&w);

    w.apply_mech(
        &MechCommand::Crank {
            crank: site.crank_id,
            dir: 1,
        },
        Some(ada),
    )
    .expect("player cranks the sawmill");

    for _ in 0..420 {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }

    let view = w.mech_view();
    let speed_of = |id: u32| view.parts.iter().find(|p| p.id == id).unwrap().speed.abs();
    let crank_w = speed_of(site.crank_id);
    let mid_w = speed_of(site.gear_pinion_id);
    let saw_w = speed_of(site.saw_id);
    // 24T->8T (3:1) spur gears + 0.16->0.08 (2:1) leather belt = 6:1 total step-up.
    assert!(
        crank_w > 1.0 && mid_w > crank_w * 2.8 && saw_w > mid_w * 1.9 && saw_w > 8.0,
        "step-up drivetrain spins saw: crank {crank_w:.2}, mid {mid_w:.2}, saw {saw_w:.2} rad/s"
    );

    // Feed the staged raw spruce cant blank down across the protruding blade teeth (aligned
    // with the disc's centre line, matching `WorkRay::Disc` presentation in `mech_saw_tests`).
    let up = site.up();
    let saw_c = site.saw_centre();
    let base = saw_c + up * (SAW_RADIUS + 0.06);
    let set_pos = |w: &mut ServerWorld, at: DVec3| {
        let i = w.index(site.cant_a).expect("cant_a exists");
        w.world.bodies[i].structure.position[0] = at;
        w.world.bodies[i].wake();
    };
    set_pos(&mut w, base);
    set_velocity(&mut w, site.cant_a, DVec3::ZERO);

    let mut fed = 0.0;
    let mut dust_seen = false;
    for _ in 0..420 {
        fed += 0.05 * DT;
        set_pos(&mut w, base - up * fed);
        set_velocity(&mut w, site.cant_a, -up * 0.05);
        w.steer(ada, &AvatarInput::default());
        w.step();
        if dust_mass(&w, "spruce_c24").0 > 0.0 {
            dust_seen = true;
            if w.solids.bodies.len() > site.frame_parts.len() + 3 {
                break;
            }
        }
    }
    let (dust, heaps) = dust_mass(&w, "spruce_c24");
    assert!(
        dust_seen && dust > 0.0,
        "saw blade cut spruce_c24 chips/dust"
    );
    assert_eq!(heaps, 1, "sawdust accumulates in one heap at the blade");

    let after_total = solids_mass(&w) + dust;
    let rel_err = (after_total - before_solids).abs() / before_solids;
    assert!(
        rel_err < 2e-3,
        "mass conserved: before {before_solids:.4} kg, solids + dust {after_total:.4} kg (err {rel_err:.3e})"
    );
}
