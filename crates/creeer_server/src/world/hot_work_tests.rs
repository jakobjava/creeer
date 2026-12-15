//! S7 round 1 (blocker 1): a server consolidating blow conserves mass
//! whole — the dent chips laid carry the PRE-blow density and
//! composition (the matter that left, at the density it left at), the
//! shed slag droplets carry the compaction loss, and parent + chips +
//! shed closes to the pre-blow mass. Both entries: the hand strike
//! (`work_body`) and the Cam trip hammer (`apply_cam_strikes`).

use super::trees_tests::put;
use super::*;
use creeer_sim::items::Item;

/// A porous hot bloom on the ground east of spawn (the S7 rig solid:
/// iron/slag 0.85/0.15 by mass, porosity 0.30, 1150 C).
fn hot_bloom(w: &ServerWorld, at: DVec3) -> creeer_sim::solid::SolidBody {
    let d = w.items.densities.as_ref().expect("densities");
    let shares = vec![
        ("iron_bloom".to_owned(), 0.85),
        ("slag_fayalite".to_owned(), 0.15),
    ];
    let inv: f64 = shares
        .iter()
        .map(|(n, f)| f / d.of(n).expect("constituent density"))
        .sum();
    let mut solid = creeer_sim::solid::SolidBody::from_base(
        creeer_sim::solid::SolidBase::Box {
            half: DVec3::new(0.10, 0.07, 0.07),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "iron_bloom",
        0.70 / inv,
        None,
    );
    solid.alloy = shares;
    solid.heat = creeer_sim::heat_state::SolidHeat::uniform(1150.0 + 273.15);
    let _ = at;
    solid
}

fn place_bloom(w: &mut ServerWorld) -> (EntityId, DVec3, DVec3) {
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = feet + east * 0.5 + up * 0.25;
    let solid = hot_bloom(w, at);
    // Top face (+Z local) square to the strike ray, as a smith lays it.
    let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, up);
    let body = super::solids::body_for_solid(&solid, at, turn, w.items.densities.as_ref())
        .expect("bloom body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    (id, at, up)
}

fn laid_since(
    w: &ServerWorld,
    before: &std::collections::BTreeSet<u64>,
) -> (f64, f64, Vec<Vec<(String, f64)>>) {
    let (mut shed, mut chips, mut comps) = (0.0, 0.0, Vec::new());
    for (id, (item, _, _)) in &w.items.laid {
        if before.contains(id) {
            continue;
        }
        if let Item::Bulk(b) = item {
            if b.composition.len() == 1 && b.composition[0].0 == "slag_fayalite" {
                shed += b.mass;
            } else {
                chips += b.mass;
                comps.push(b.composition.clone());
            }
        }
    }
    (shed, chips, comps)
}

fn ledger(
    w: &ServerWorld,
    id: EntityId,
    before_ids: &std::collections::BTreeSet<u64>,
    mass_before: f64,
    alloy_before: &[(String, f64)],
    label: &str,
) {
    let parent = w
        .solids
        .bodies
        .get(&id)
        .unwrap_or_else(|| {
            panic!(
                "bloom {id:?} remains (bodies: {:?})",
                w.solids
                    .bodies
                    .iter()
                    .map(|(k, s)| (*k, s.mass(), s.cells().len()))
                    .collect::<Vec<_>>()
            )
        })
        .mass();
    let (shed, chips, comps) = laid_since(w, before_ids);
    let created = parent + shed + chips - mass_before;
    println!(
        "{label} ledger: before {mass_before:.6} kg = parent {parent:.6} + shed {shed:.6} + chips {chips:.6} (created {created:+.6} kg)"
    );
    assert!(shed > 0.0, "{label}: slag droplets laid (shed {shed})");
    assert!(chips > 0.0, "{label}: dent chips laid (chips {chips})");
    assert!(
        created.abs() <= 1e-9,
        "{label}: mass created {created:+.6} kg (parent {parent}, shed {shed}, chips {chips}, before {mass_before})"
    );
    for comp in &comps {
        assert_eq!(
            comp.as_slice(),
            alloy_before,
            "{label}: chips carry pre-blow composition"
        );
    }
}

fn steel_head(w: &ServerWorld) -> super::locked_head::LockedHead {
    let law = w
        .items
        .densities
        .as_ref()
        .expect("densities")
        .law("steel_hardened")
        .expect("head steel");
    super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Blunt {
            tip_radius: creeer_math::det::cbrt(
                3.0 * 50.0 / (4.0 * std::f64::consts::PI * law.density),
            ),
        },
        hardness_pa: law.hardness,
        material: "steel_hardened".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    }
}

#[test]
#[test]
fn a_many_cell_hot_blow_full_path_stays_inside_the_tick_budget() {
    // Round-1 minor 7: clean-window estimator over the FULL server hand
    // path (resolution + raycast + sizing + compaction cell rebuild +
    // commit + laying) on a 32-cell porous bloom — bounding the
    // O(cells) compaction against the 5 ms worst-tick budget.
    use std::time::Instant;
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    put(&mut w, ada, feet);
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = feet + east * 0.5 + up * 0.25;
    let d = w.items.densities.as_ref().expect("densities");
    let shares = vec![
        ("iron_bloom".to_owned(), 0.85),
        ("slag_fayalite".to_owned(), 0.15),
    ];
    let inv: f64 = shares
        .iter()
        .map(|(n, f)| f / d.of(n).expect("constituent density"))
        .sum();
    let mut cells = Vec::new();
    for ix in 0..4 {
        for iy in 0..4 {
            for iz in 0..2 {
                #[allow(clippy::cast_precision_loss)]
                let c = DVec3::new(
                    -0.06 + 0.04 * ix as f64,
                    -0.06 + 0.04 * iy as f64,
                    -0.02 + 0.04 * iz as f64,
                );
                cells.push(
                    creeer_sim::solid::shapes::cell_box(
                        c,
                        DVec3::splat(0.02),
                        creeer_sim::solid::FaceSurface::Natural,
                    )
                    .expect("cell"),
                );
            }
        }
    }
    let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, up);
    // Placement is a closure: accumulated dents eventually part a corner
    // (the entity severs), and the rig simply lays a fresh bloom then —
    // placement sits outside every timed window.
    let mut place = |w: &mut ServerWorld| {
        let mut solid =
            creeer_sim::solid::SolidBody::from_cells(cells.clone(), "iron_bloom", 0.70 / inv, None);
        solid.alloy = shares.clone();
        solid.heat = creeer_sim::heat_state::SolidHeat::uniform(1150.0 + 273.15);
        let density0 = solid.density;
        let vol0 = solid.volume();
        let body = super::solids::body_for_solid(&solid, at, turn, w.items.densities.as_ref())
            .expect("bloom body");
        let id = w.add_body(body, None);
        w.solids.bodies.insert(id, solid);
        (id, density0, vol0)
    };
    let (mut id, mut density_before, mut vol0) = place(&mut w);
    let head = steel_head(&w);
    let mut best = f64::INFINITY;
    let mut first_worst = 0.0f64;
    for batch in 0..16 {
        let mut worst = 0.0f64;
        for blow in 0..25 {
            // Re-aim from the body's current pose (blows knock it about;
            // the rig zeroes its velocity so the aim stays put).
            if w.index(id).is_none() || !w.solids.bodies.contains_key(&id) {
                (id, density_before, vol0) = place(&mut w);
            }
            let idx = w.index(id).expect("placed bloom index");
            let (pos, turn) = {
                let s = &w.world.bodies[idx].structure;
                (s.position[0], s.orientation[0])
            };
            {
                let s = &mut w.world.bodies[idx].structure;
                s.velocity[0] = DVec3::ZERO;
                s.angular_velocity[0] = DVec3::ZERO;
            }
            let up_b = turn * DVec3::Z;
            // Aim at a live cell centre (the tiled cells shrink about the
            // centroid each blow, so scale the old centres by the shrink).
            let vol_now = w.solids.bodies[&id].volume();
            let k_now = creeer_math::det::cbrt(vol_now / vol0);
            let hit_local = [(0.02, 0.02), (0.06, -0.02), (-0.02, -0.06)]
                .iter()
                .find_map(|&(cx, cy)| {
                    w.solids.bodies[&id]
                        .raycast(DVec3::new(cx * k_now, cy * k_now, 0.85), DVec3::NEG_Z, 1.5)
                        .map(|h| h.point)
                })
                .expect("a cell top to aim at");
            let aim = pos + turn * hit_local;
            let t = Instant::now();
            let removed = w.work_body(Some(ada), id, (aim + up_b * 0.4, -up_b), (245.25, 0.0, &head));
            worst = worst.max(t.elapsed().as_secs_f64());
            assert!(
                removed.is_some_and(|v| v > 0.0),
                "perf blow {batch}/{blow} dents: {removed:?} (notes: {:?})",
                w.take_notes()
            );
        }
        if batch == 0 {
            first_worst = worst;
        }
        best = best.min(worst);
    }
    let after = w.solids.bodies[&id].density;
    println!(
        "many-cell full-path blows: clean-window worst {:.4} ms, first-batch worst {:.4} ms, density {density_before:.1} -> {after:.1}",
        best * 1e3,
        first_worst * 1e3
    );
    assert!(after > density_before, "perf blows really consolidated");
    assert!(
        best < 5e-3,
        "clean-window worst hot blow {best:.5} s must stay inside the 5 ms tick budget"
    );
}

#[test]
#[should_panic(expected = "no material row")]
fn laying_a_shed_phase_with_no_row_refuses_loudly() {
    // Law 2: a missing property is a gap in the data, never an invented
    // constant — the lay path must refuse, not fall back to 3600/900/1.0.
    let mut w = super::tests::world();
    w.lay_shed_droplets(&[("no_such_slag".to_owned(), 0.1)], DVec3::ZERO, 1423.15);
}

#[test]
#[test]
fn hand_and_cam_entries_consolidate_identically_at_equal_energy() {
    // Round-1 minor 6: the ACTUAL hand locked-contact entry
    // (`work_body`) and the ACTUAL Cam entry (`apply_cam_strikes`) at
    // equal delivered energy (245.25 J, same steel head) must leave
    // identical compaction outcomes: removed volume, resulting
    // density/porosity, shed mass, chips mass.
    let run = |cam: bool| {
        let mut w = super::tests::world();
        let ada = w.avatar_of("ada");
        let feet = w.ground_under(w.spawn());
        put(&mut w, ada, feet);
        let (id, at, up) = place_bloom(&mut w);
        let before_ids: std::collections::BTreeSet<u64> = w.items.laid.keys().copied().collect();
        if cam {
            let axle = w.mech.world.mount_axle(
                creeer_sim::mech_world::MountHost::World,
                at + up,
                DVec3::X,
                0.04,
                0.8,
            );
            let cam_id = w
                .mech
                .world
                .attach_to_axle(
                    axle,
                    creeer_sim::mech_world::MechKind::Cam {
                        lift: 0.5,
                        hammer_mass: 50.0,
                        arm_len: 0.7,
                    },
                    0.0,
                )
                .expect("cam mounts");
            w.apply_cam_strikes(&[creeer_sim::mech_world::CamStrike {
                cam_id,
                target: Some(id.0),
                at: at + up * 0.07,
                impulse: -up * 100.0,
                energy: 245.25,
            }]);
        } else {
            let head = steel_head(&w);
            let removed = w.work_body(Some(ada), id, (at + up * 0.4, -up), (245.25, 0.0, &head));
            assert!(
                removed.is_some_and(|v| v > 0.0),
                "hand blow dents: {removed:?}"
            );
        }
        let parent = w.solids.bodies.get(&id).expect("bloom remains").clone();
        let (shed, chips, _) = laid_since(&w, &before_ids);
        (parent.density, parent.mass(), shed, chips)
    };
    let (d_hand, m_hand, shed_hand, chips_hand) = run(false);
    let (d_cam, m_cam, shed_cam, chips_cam) = run(true);
    println!(
        "entry equality: hand density {d_hand} mass {m_hand} shed {shed_hand} chips {chips_hand}; \
         cam density {d_cam} mass {m_cam} shed {shed_cam} chips {chips_cam}"
    );
    assert!(
        (d_hand - d_cam).abs() <= 1e-9,
        "density {d_hand} vs {d_cam}"
    );
    assert!((m_hand - m_cam).abs() <= 1e-9, "mass {m_hand} vs {m_cam}");
    assert!(
        (shed_hand - shed_cam).abs() <= 1e-9,
        "shed {shed_hand} vs {shed_cam}"
    );
    assert!(
        (chips_hand - chips_cam).abs() <= 1e-9,
        "chips {chips_hand} vs {chips_cam}"
    );
    assert!(
        shed_hand > 0.0 && chips_hand > 0.0,
        "both entries consolidated"
    );
}

#[test]
fn a_standing_stem_never_hot_works_on_the_standing_path() {
    // Round-1 minor 5 pin: the standing stem persists as a Cut summary
    // (notch depths), which cannot carry compaction density/alloy — a
    // hot-worked standing stem would recreate its shed mass on reload.
    // The standing path therefore passes no hot data by construction:
    // a blunt blow on a standing stem bruises/chips as before, lays no
    // shed slag, and leaves the played solid at species density.
    let (mut w, ada, t, _tree, east) = super::trees_tests::axehand();
    super::trees_tests::stand(&mut w, ada, &t, east, 0.7);
    let head = steel_head(&w);
    let swing = creeer_sim::strike::Swing {
        spin: 0.0,
        speed: 5.0,
        energy: 120.0,
        mass: 5.0,
        raise: 0.0,
        strike: 0.0,
    };
    let up = t.base.normalize();
    let at = t.base + up * 1.2 + east * 0.05;
    let before_ids: std::collections::BTreeSet<u64> = w.items.laid.keys().copied().collect();
    let out = w.contact_standing_tree(ada, t.id, at, -east, (&swing, &head));
    assert!(
        out.is_some(),
        "the standing strike lands (notes: {:?})",
        w.take_notes()
    );
    let wood = w.trees.forest.as_ref().expect("forest").species[usize::from(t.species)]
        .wood
        .clone();
    let species_density = w
        .items
        .densities
        .as_ref()
        .expect("densities")
        .of(&wood)
        .expect("species density");
    let played = w.solids.standing.get(&t.id).expect("played stem solid");
    assert_eq!(
        played.density, species_density,
        "standing solid never densifies"
    );
    assert!(
        played.alloy.is_empty(),
        "standing solid carries no alloy/compaction state"
    );
    let (shed, _, _) = laid_since(&w, &before_ids);
    assert_eq!(shed, 0.0, "no shed slag laid on the standing path");
}

#[test]
fn a_hand_blow_on_a_hot_bloom_conserves_mass_server_side() {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    put(&mut w, ada, feet);
    let (id, at, up) = place_bloom(&mut w);
    let (mass_before, alloy_before) = {
        let s = &w.solids.bodies[&id];
        (s.mass(), s.alloy.clone())
    };
    let before_ids: std::collections::BTreeSet<u64> = w.items.laid.keys().copied().collect();
    let head = steel_head(&w);
    let removed = w.work_body(Some(ada), id, (at + up * 0.4, -up), (245.25, 0.0, &head));
    assert!(
        removed.is_some_and(|v| v > 0.0),
        "the hand blow must dent the bloom, got {removed:?} (notes: {:?})",
        w.take_notes()
    );
    ledger(&w, id, &before_ids, mass_before, &alloy_before, "hand");
}

#[test]
fn a_cam_blow_on_a_hot_bloom_conserves_mass_server_side() {
    let mut w = super::tests::world();
    let (id, at, up) = place_bloom(&mut w);
    let (mass_before, alloy_before) = {
        let s = &w.solids.bodies[&id];
        (s.mass(), s.alloy.clone())
    };
    let axle = w.mech.world.mount_axle(
        creeer_sim::mech_world::MountHost::World,
        at + up,
        DVec3::X,
        0.04,
        0.8,
    );
    let cam = w
        .mech
        .world
        .attach_to_axle(
            axle,
            creeer_sim::mech_world::MechKind::Cam {
                lift: 0.5,
                hammer_mass: 50.0,
                arm_len: 0.7,
            },
            0.0,
        )
        .expect("cam mounts");
    let before_ids: std::collections::BTreeSet<u64> = w.items.laid.keys().copied().collect();
    w.apply_cam_strikes(&[creeer_sim::mech_world::CamStrike {
        cam_id: cam,
        target: Some(id.0),
        at: at + up * 0.07,
        impulse: -up * 100.0,
        energy: 245.25,
    }]);
    ledger(&w, id, &before_ids, mass_before, &alloy_before, "cam");
}
