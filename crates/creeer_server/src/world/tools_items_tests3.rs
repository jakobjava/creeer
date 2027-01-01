//! Tools are items, part 3 (split from `tools_items_tests2.rs` for the line limit):
//! review blockers/minor 4 — drop-to-empty miss, locked-entity wear, unknown material;
//! GS-3 — the blow's edge from the held tool's pose (roll staging shared below).

use super::tools_items_tests::steel_axe;
use super::tools_items_tests::{held_swing, log_and_ada};
use super::trees_tests::wait;
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_net::message::{Hold, Target};
use creeer_sim::items::{Form, Item, Piece};
use creeer_sim::solid::FaceSurface;

#[test]
fn a_tool_dropped_mid_raise_lands_no_blow() {
    // Blocker 2 (review): a tool dropped mid-raise must not cut — empty hands at
    // the blow miss, however the swing was locked when it began.
    let (mut w, ada, id, at, _way) = log_and_ada();
    steel_axe(&mut w, ada);
    wait(&mut w, ada, 30);
    let before = w.solids.bodies[&id].volume();
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(id),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    )
    .unwrap();
    w.apply(&Command::Drop, Some(ada)).unwrap();
    wait(&mut w, ada, 200);
    // (Blows/misses are last-tick only; the report tells the whole swing.)
    let reports = w.take_reports();
    assert!(
        reports.iter().any(|r| r.by == ada && r.missed),
        "the miss is told: {reports:?}"
    );
    assert_eq!(
        w.solids.bodies[&id].volume(),
        before,
        "the log was not cut by empty hands"
    );
}

#[test]
fn a_swap_wears_the_axe_not_the_stone() {
    // Blocker 3 (review): wear (and binding load) go to the entity locked at the
    // swing's start, never to whatever is carried at the blow.
    let (mut w, ada, id, at, _way) = log_and_ada();
    steel_axe(&mut w, ada);
    wait(&mut w, ada, 30);
    let axe = w.carried(ada).expect("the axe in hand");
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(id),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    )
    .unwrap();
    let due = {
        let swing = held_swing(&w, ada);
        #[allow(clippy::cast_precision_loss)]
        #[allow(clippy::cast_possible_truncation)] // ticks, not ages
        let d = (swing.to_blow() / DT).round() as u64;
        d + 5
    };
    w.apply(&Command::Drop, Some(ada)).unwrap();
    let stone_piece = Piece::solid(
        "chert",
        2580.0,
        Form::Lump {
            size: DVec3::new(0.1, 0.08, 0.06),
        },
    );
    w.put_in_hands(ada, Item::Piece(stone_piece, Vec::new()))
        .unwrap();
    let stone = w.carried(ada).expect("the stone in hand");
    wait(&mut w, ada, due);
    let axe_wear = w.items.bodies[&axe].head().expect("axe head").wear;
    let stone_wear = w.items.bodies[&stone].head().expect("stone head").wear;
    println!("axe wear {axe_wear:.2e}, stone wear {stone_wear:.2e}");
    assert!(axe_wear > 0.0, "the locked axe wore");
    assert_eq!(stone_wear, 0.0, "the stone in hand did not wear");
}

#[test]
fn a_tool_of_unknown_material_is_refused() {
    // Minor 4 (review): no silent hardness-0 fallback — a held head whose material
    // the packs do not know refuses the swing outright.
    let (mut w, ada, id, at, _way) = log_and_ada();
    let mystery = Piece::solid(
        "unobtainium",
        1000.0,
        Form::Lump {
            size: DVec3::new(0.1, 0.08, 0.06),
        },
    );
    w.put_in_hands(ada, Item::Piece(mystery, Vec::new()))
        .unwrap();
    wait(&mut w, ada, 30);
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let refused = w.apply(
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
    let why = refused.expect_err("an unknown material refuses");
    assert!(why.contains("material"), "refused for its material: {why}");
}

/// The turn of what ada holds now (its node's world orientation).
pub(super) fn held_turn(w: &ServerWorld, ada: EntityId) -> DQuat {
    let held = w.carried(ada).expect("a held tool");
    w.world.bodies[w.index(held).expect("the held tool")]
        .structure
        .orientation[0]
}

/// Steer what ada holds at `turn` for `ticks`: the player's hands mean that
/// turn each tick (offset following where the load now hangs), as a client
/// sends its `Hold` every tick while a tool is held rolled.
pub(super) fn steer_held_turn(w: &mut ServerWorld, ada: EntityId, turn: DQuat, ticks: u32) {
    for _ in 0..ticks {
        let Some(held) = w.carried(ada) else {
            return;
        };
        let centre = w.world.bodies[w.index(ada).expect("ada")]
            .structure
            .position[0];
        let pos = w.world.bodies[w.index(held).expect("held")]
            .structure
            .position[0];
        w.steer(
            ada,
            &AvatarInput {
                hold: Some(Hold {
                    offset: pos - centre,
                    turn,
                    steady: false,
                    lays: false,
                }),
                facing: DVec3::ZERO,
                ..AvatarInput::default()
            },
        );
        w.step();
    }
}

/// Steer what ada holds until its haft (entity +X) lies along `want`
/// (world, unit; sign-free: the edge is a line, so the nearer end is
/// kept), and settle there. The natural carry's facing in these
/// stances sits diagonal to the workpiece grain, so staging by a blind
/// quarter-yaw lands cleave-side of the sizing threshold either way —
/// staging by the target haft direction is the rolled pose itself.
pub(super) fn steer_haft_along(w: &mut ServerWorld, ada: EntityId, want: DVec3) -> DQuat {
    let q = held_turn(w, ada);
    let haft = q * DVec3::X;
    let want = want.normalize();
    let want = if want.dot(haft) < 0.0 { -want } else { want };
    // The blade upright over the haft, as these blows were staged from the first: which way it
    // faces turns the edge too (ADR-0170).
    let up = w.world.bodies[w.index(ada).expect("ada")]
        .structure
        .position[0];
    let turn = up.reject_from(want).try_normalize().map_or_else(
        || (DQuat::from_rotation_arc(haft, want) * q).normalize(),
        |blade| DQuat::from_mat3(&DMat3::from_cols(want, blade, want.cross(blade))).normalize(),
    );
    steer_held_turn(w, ada, turn, 120);
    turn
}

/// Steer what ada holds to have its blade upright, its haft as it points.
pub(super) fn blade_upright(w: &mut ServerWorld, ada: EntityId) {
    let haft = held_turn(w, ada) * DVec3::X;
    steer_haft_along(w, ada, haft);
}

/// Steer what ada holds haft-across solid `id`'s grain (the notch pose),
/// settling there and returning the meant turn for steering through a swing.
pub(super) fn haft_across_grain(w: &mut ServerWorld, ada: EntityId, id: EntityId) -> DQuat {
    let grain = grain_world(w, id);
    let up = w.world.bodies[w.index(id).expect("the solid")]
        .structure
        .position[0]
        .normalize();
    steer_haft_along(w, ada, grain.cross(up))
}

/// A single solid body's grain axis in the world (its body orientation
/// composed with its local grain; the test logs are single solids).
pub(super) fn grain_world(w: &ServerWorld, id: EntityId) -> DVec3 {
    let orient = w.world.bodies[w.index(id).expect("the solid")]
        .structure
        .orientation[0];
    orient * w.solids.bodies[&id].grain.unwrap_or(DVec3::Z)
}

/// The point on `id`'s side facing ada, at its centre height: a square
/// blow on the bark there (the swing's way runs into the face, not along
/// it), so the contact notches or cleaves instead of peeling bark off.
fn log_side_at(w: &ServerWorld, ada: EntityId, id: EntityId) -> DVec3 {
    let pos = w.world.bodies[w.index(id).expect("the log")]
        .structure
        .position[0];
    let me = w.world.bodies[w.index(ada).expect("ada")]
        .structure
        .position[0];
    let up = pos.normalize();
    let to_ada = (me - pos).reject_from(up).normalize();
    pos + to_ada * 0.15
}

/// Whether `id`'s solid carries a split (along-grain cleave) face.
fn has_split_face(w: &ServerWorld, id: EntityId) -> bool {
    w.solids.bodies[&id]
        .cells()
        .iter()
        .any(|c| c.faces.iter().any(|f| f.surface == FaceSurface::Split))
}

#[test]
fn yawing_the_held_axe_a_quarter_turn_cleaves_where_the_unyawed_blow_notches() {
    // GS-3 (audit row 11, ADR-0071 D2b): no blade mode — the blow's edge is
    // the held axe's own edge axis in its pose at the blow. The edge runs
    // along the haft. Haft across the log's grain: the blow notches —
    // CutWood only, "the groove deepens". Haft turned a quarter about up
    // onto the grain (the Turn action; measured: the natural carry sits
    // diagonal here, so staging names the target haft direction via
    // `steer_haft_along` — a yaw staging, not the Roll action about the
    // haft, which leaves the haft-parallel edge invariant): the same
    // edge cleaves (ADR-0048) — Split faces, a long split run out where
    // the notch took a V.
    let run = |yawed: bool| -> (f64, Vec<String>, bool) {
        let (mut w, ada, id, _at, _way) = log_and_ada();
        steel_axe(&mut w, ada);
        wait(&mut w, ada, 30);
        let at = log_side_at(&w, ada, id);
        let before = w.solids.bodies[&id].volume();
        let grain = grain_world(&w, id);
        let up = w.world.bodies[w.index(ada).unwrap()].structure.position[0].normalize();
        let turn = if yawed {
            steer_haft_along(&mut w, ada, grain)
        } else {
            steer_haft_along(&mut w, ada, grain.cross(up))
        };
        let swing = held_swing(&w, ada);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(id),
                    at,
                    seen: now,
                },
                started: now,
            },
            Some(ada),
        )
        .unwrap();
        #[allow(clippy::cast_possible_truncation)]
        let due = ((swing.to_blow() / DT).round() as u64 + 2) as u32;
        steer_held_turn(&mut w, ada, turn, due);
        let split = has_split_face(&w, id);
        (
            before - w.solids.bodies[&id].volume(),
            w.take_notes().into_iter().map(|(_, n)| n).collect(),
            split,
        )
    };
    let (notch_vol, notch_notes, notch_split) = run(false);
    let (cleave_vol, cleave_notes, cleave_split) = run(true);
    println!(
        "unyawed removed {notch_vol:.3e} m3 notes {notch_notes:?}; \
         yawed removed {cleave_vol:.3e} m3 notes {cleave_notes:?}"
    );
    assert!(notch_vol > 0.0, "the unyawed blow bit nothing");
    assert!(
        !notch_split && notch_notes.iter().any(|n| n.contains("groove")),
        "unyawed must notch, not cleave: split {notch_split}, notes {notch_notes:?}"
    );
    assert!(cleave_vol > 0.0, "the yawed blow bit nothing");
    assert!(
        cleave_split && cleave_notes.iter().any(|n| n.contains("split")),
        "yawed must cleave along the grain: split {cleave_split}, notes {cleave_notes:?}"
    );
    // Measured on this staging (deterministic): the cleave out-removes the
    // notch ~60x. First principles (ADR-0048 integrals): the wedge pays
    // crushing pressure over its engaged length for a few mm of depth at
    // this incidence (`normal_cos` ~0.5 here, so fresh-surface energy is
    // quartered), while the cleave's kerf runs far along the grain priced
    // at G_split — reach = share·E/G_split/width, no crushing integral.
    assert!(
        cleave_vol > 10.0 * notch_vol,
        "cleave {cleave_vol:.3e} m3 against notch {notch_vol:.3e} m3"
    );
}

#[test]
fn a_mid_swing_swap_still_changes_no_head() {
    // GS-3 with the W3-4 locking proofs: identity (entity, profile,
    // hardness, material) locks at swing start; only the edge follows the
    // locked tool's pose at the blow. A turned strike (haft yawed along
    // the grain, as above) whose axe is swapped for a stone during the
    // raise still lands as the turned axe's cleave — Split faces and
    // kerf volume in the turned band — never as the stone's blunt tap.
    // (Round-2 staging: after the swap the dropped axe's orientation is
    // pinned to the staged turn through the raise below, so the volume
    // reflects the locked head's presentation — its free pitch as it
    // falls moved the ratio to 0.354 under the merged hull physics,
    // outside the band this test pins. Volumes agree to the band, not
    // bit-exactly: the stone in hand still perturbs the striker.)
    let run = |swap: bool| -> (f64, bool) {
        let (mut w, ada, id, _at, _way) = log_and_ada();
        steel_axe(&mut w, ada);
        wait(&mut w, ada, 30);
        let grain = grain_world(&w, id);
        let turn = steer_haft_along(&mut w, ada, grain);
        let at = log_side_at(&w, ada, id);
        let before = w.solids.bodies[&id].volume();
        let swing = held_swing(&w, ada);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(id),
                    at,
                    seen: now,
                },
                started: now,
            },
            Some(ada),
        )
        .unwrap();
        #[allow(clippy::cast_possible_truncation)]
        let due = ((swing.to_blow() / DT).round() as u64 + 5) as u32;
        if swap {
            let axe = w.carried(ada).expect("the axe in hand");
            w.apply(&Command::Drop, Some(ada)).unwrap();
            let stone = Piece::solid(
                "chert",
                2580.0,
                Form::Lump {
                    size: DVec3::new(0.1, 0.08, 0.06),
                },
            );
            w.put_in_hands(ada, Item::Piece(stone, Vec::new())).unwrap();
            for _ in 0..due {
                if let Some(i) = w.index(axe) {
                    let s = &mut w.world.bodies[i].structure;
                    s.orientation[0] = turn;
                    s.angular_velocity[0] = DVec3::ZERO;
                }
                w.steer(ada, &AvatarInput::default());
                w.step();
            }
        } else {
            wait(&mut w, ada, u64::from(due));
        }
        (
            before - w.solids.bodies[&id].volume(),
            has_split_face(&w, id),
        )
    };
    let (control, control_split) = run(false);
    let (swapped, swapped_split) = run(true);
    println!("turned cleave control {control:.6e} m3, swapped {swapped:.6e} m3");
    assert!(control > 0.0 && control_split, "the rolled control cleaved");
    assert!(
        swapped_split,
        "the swapped blow still cleaved with the locked axe"
    );
    assert!(
        (0.4..2.5).contains(&(swapped / control)),
        "swap moved the cleave: {control:.3e} -> {swapped:.3e}"
    );
}
