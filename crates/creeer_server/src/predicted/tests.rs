//! (G1.2e, ADR-0025.) The player's own avatar predicted as it walks into things: crates in
//! its path, with the bodies near it predicted too. What the server knows and the client does
//! not shows as a correction; the gate is corrections over 1 cm ≤ 1 % of them on a lossless
//! link (`docs/milestones/done/g1-plan.md`).

use crate::server::tests::Game;
use crate::world::tests::world;
use creeer_math::glam::DVec3;
use creeer_net::entity::{EntityId, Kind};
use creeer_net::link::Conditions;
use creeer_net::message::Command;
use creeer_net::quant::BodyState;
use creeer_net::snapshot::Snapshot;
use std::collections::BTreeMap;
use std::time::Duration;

/// 100–130 ms each way, one packet in twenty lost.
fn slow() -> Conditions {
    Conditions {
        latency: Duration::from_millis(100),
        jitter: Duration::from_millis(30),
        loss: 0.05,
    }
}

/// The placements of the crates the measures run over: walking into a row of crates is chaotic
/// (a centimetre moves a correction by centimetres), so each is a sample of an ensemble.
const PLACEMENTS: u32 = 8;

/// A player walks east at 3 m/s through a row of six crates about 3 m ahead (one each metre),
/// over `link` (none: lossless and at once); `placement` (0..[`PLACEMENTS`]) moves the row a
/// little, its crates 0.56-0.63 m apart across and 3.00-3.14 m ahead.
fn walk_into_crates(link: Option<Conditions>, placement: u32) -> Game {
    let (across, ahead) = (
        0.56 + 0.01 * f64::from(placement),
        3.0 + 0.02 * f64::from(placement),
    );
    let mut w = world();
    let up = w.spawn().normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    for k in 0..6 {
        let side = f64::from(k % 3) - 1.0;
        let at = w.ground_under(w.spawn() + east * (ahead + f64::from(k)) + north * side * across);
        w.apply(&Command::Crate(at + at.normalize() * 0.6), None)
            .unwrap();
    }
    let mut game = Game::new(w);
    game.join("ada", link);
    game.run(90, |_| (DVec3::ZERO, false));
    game.run(240, |_| (east * 3.0, false));
    game
}

#[test]
fn walking_into_crates_is_predicted() {
    // Gated over the ensemble of placements (G1.3i, as Baker et al. 2015 test a chaotic model by
    // an ensemble): the median and the worst share of corrections over 1 cm, and the largest
    // correction, each a tenth above what was measured at the spawn moved to a temperate
    // latitude (2026-10-22): lossless 0-4 of 163 over 1 cm (median 2), the largest 2.9 cm;
    // slow and lossy 5-25 of 148 (median 16), the largest 12.8 cm. The old spawn, by the pole,
    // measured lossless 0-1 and slow 3-10 (median 6.5): on level ground the character's box
    // meets upright crates face to face, a contact a quantum of tilt turns (ADR-0025, amended).
    // G2.10, an impact's budget counting the joints before the step (ADR-0005): every impact in
    // a group with the person's legs had stopped the whole group dead, the crates struck
    // included, alike on the server and the client. They now fly on as struck: lossless 1-9 of
    // 163 over 1 cm (median 1.5, the largest 2.6 cm), the worst share 0.0245 → 0.0552; slow
    // 13-28 of 148 (the largest 9.1 cm), the median share 0.108 → 0.141. Those two gates a tenth
    // above (0.027 → 0.061, 0.12 → 0.156); the rest are not moved.
    for (link, median, worst, largest) in [
        (None, 0.014, 0.061, 0.032),
        (Some(slow()), 0.156, 0.19, 0.14),
    ] {
        let mut shares = Vec::new();
        for placement in 0..PLACEMENTS {
            let c = walk_into_crates(link, placement).clients[0].0.corrections();
            assert!(c.count > 100, "{placement}: {c:?}");
            assert!(c.largest < largest, "{placement}: {c:?}");
            shares.push(f64::from(c.over_a_centimetre) / f64::from(c.count));
        }
        shares.sort_by(f64::total_cmp);
        let n = shares.len();
        let middle = 0.5 * (shares[n / 2 - 1] + shares[n / 2]);
        assert!(
            middle <= median && shares[n - 1] <= worst,
            "{link:?}: {shares:?}"
        );
    }
}

#[test]
fn the_crates_are_drawn_where_the_server_rests_them() {
    let mut game = walk_into_crates(Some(slow()), 4);
    game.run(300, |_| (DVec3::ZERO, false));
    let client = &game.clients[0].0;
    let poses = client.poses();
    let world = &game.server.world;
    let mut resting = 0;
    for (id, body) in world.ids().iter().zip(&world.world.bodies) {
        if body.sleep.asleep && body.shapes.len() == 1 {
            resting += 1;
            let off = (poses[id].position - body.structure.position[0]).length();
            assert!(off < 0.01, "{id:?} drawn {off} m off");
        }
    }
    assert!(resting >= 6, "{resting} at rest");
}

/// A body resting on a structure is not predicted (the prediction has no structures: it fell
/// through the footbridge's deck while the snapshots were late, G2.11 Q), nor one on top of it
/// (the second test weight fell through the first); one as near beside them is.
#[test]
fn a_body_resting_on_a_structure_is_not_predicted() {
    use creeer_math::glam::DQuat;
    use creeer_net::entity::{Carried, EntityId, Frame, Kind, Look, Matter, Shape, Steadied};
    use creeer_net::{quant::BodyState, snapshot::Snapshot};
    use std::collections::BTreeMap;
    let still = |p: DVec3| BodyState::new(p, DQuat::IDENTITY, (DVec3::ZERO, DVec3::ZERO), true);
    // A deck board 1 m long, 50 mm thick; a 1 t test weight on it, and one 2 m along beside it.
    let at = DVec3::new(0.0, 6_370_000.0, 0.0);
    let board = Frame {
        nodes: vec![DVec3::new(-0.5, 0.0, 0.0), DVec3::new(0.5, 0.0, 0.0)],
        members: vec![[0, 1]],
        radius: 0.025,
        radii: vec![0.025],
        boxes: vec![None],
    };
    let weight = || {
        let matter = Matter {
            mass: 1000.0,
            friction: 0.6,
            restitution: 0.1,
            surface: [1e10, 0.3, 0.002],
            predicted: true,
            colour: None,
            glow: None,
        };
        Kind::Body(Shape::Box(DVec3::new(0.5, 0.3, 0.315)), matter)
    };
    let mut kinds = BTreeMap::from([
        (EntityId(1), Kind::Structure(board)),
        (EntityId(2), weight()),
        (EntityId(3), weight()),
        (EntityId(4), weight()),
    ]);
    let states = BTreeMap::from([
        (EntityId(1), still(at)),
        (EntityId(2), still(at + DVec3::new(0.0, 0.33, 0.0))),
        (EntityId(3), still(at + DVec3::new(0.0, 0.33, 2.0))),
        (EntityId(4), still(at + DVec3::new(0.0, 0.94, 0.0))),
    ]);
    let snapshot = Snapshot {
        tick: 1,
        last_input: 0,
        states,
        stale: Vec::new(),
    };
    // The player between the two, as near each.
    let reach = super::nearby::Reach::of(&still(at + DVec3::new(0.0, 1.0, 1.0)), 0);
    let chosen: Vec<EntityId> = (super::nearby::chosen(&snapshot, &kinds, &reach, &[]).iter())
        .map(|c| c.0)
        .collect();
    assert_eq!(chosen, [EntityId(3)]);
    // Nor what a free hand holds down (ADR-0128).
    let down = Some(Steadied::Body(EntityId(3)));
    let (player, look, fallen) = ("ada".into(), Look::default(), false);
    let carries = Some(Carried::new(EntityId(9), DVec3::ZERO, true).steadying(down));
    #[rustfmt::skip]
    let ada = Kind::Character { player, look, fallen, carries };
    kinds.insert(EntityId(8), ada);
    assert!(super::nearby::chosen(&snapshot, &kinds, &reach, &[]).is_empty());
}

/// A prediction with no bodies yet, its avatar id, and the avatar centre standing at the
/// spawn (ground plus its centre's height above the feet, m): stage snapshots from these.
fn staged() -> (super::Predicted, EntityId, DVec3) {
    let w = world();
    let ground = w.spawn();
    let at = ground + ground.normalize() * creeer_sim::character::heights().0;
    let data = creeer_data::Data::base();
    let p = super::Predicted::new(crate::world::tests::terrain(), None, &data);
    (p, EntityId(7), at)
}

fn snap(
    tick: u32,
    last_input: u32,
    avatar: EntityId,
    state: BodyState,
    stale: Vec<EntityId>,
) -> Snapshot {
    Snapshot {
        tick,
        last_input,
        states: BTreeMap::from([(avatar, state)]),
        stale,
    }
}

/// The standing orientation at `at` (its up along the planet radius there) and no motion.
fn still_state(at: DVec3) -> BodyState {
    let up = at.normalize();
    let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Y, up);
    BodyState::new(at, turn, (DVec3::ZERO, DVec3::ZERO), false)
}

#[test]
fn reconcile_skips_a_snapshot_that_left_the_avatar_stale() {
    let (mut p, avatar, at) = staged();
    let kinds: BTreeMap<EntityId, Kind> = BTreeMap::new();
    let east = creeer_terrain::geology::deposits::tangent_frame(at.normalize()).0;
    let baseline = still_state(at);
    let rec = |p: &mut super::Predicted, s: &Snapshot| p.reconcile(s, (avatar, &kinds), |_| None);
    rec(&mut p, &snap(90, 0, avatar, baseline, Vec::new()));
    assert_eq!(p.reconciled_tick(), Some(90), "staging at tick 90");
    for _ in 0..30 {
        p.input(east * 3.0, false, DVec3::ZERO);
    }
    let before = p.avatar_position().expect("avatar after walking inputs");
    let (count, rewinds, pending) = (p.corrections.count, p.corrections.rewinds, p.pending());
    // Tick 100, but the budget left the avatar out: its state is still the tick-90 baseline
    // (input 0) while the server has applied inputs up to 20. Reconciling to it would replay
    // only inputs 21.. from that baseline and throw away the walk of inputs 1..20 (~0.8 m at
    // 5 m/s over 10 ticks in the audit; here the same drop over 20 walked ticks).
    rec(&mut p, &snap(100, 20, avatar, baseline, vec![avatar]));
    let after = p
        .avatar_position()
        .expect("avatar after the stale snapshot");
    let jump = (after - before).length();
    assert_eq!(
        p.reconciled_tick(),
        Some(90),
        "stale tick-100 reconciled (jump {jump:.3} m)"
    );
    assert_eq!(after, before, "pose moved {jump:.3} m on a stale snapshot");
    assert_eq!(
        p.corrections.count, count,
        "stale snapshot counted a correction"
    );
    assert_eq!(p.corrections.rewinds, rewinds, "stale snapshot rewound");
    assert_eq!(
        p.pending(),
        pending,
        "stale snapshot dropped pending inputs"
    );
    // The next included snapshot (tick 101, the predicted motion after input 30) reconciles:
    // on the agreeing fast path the pose does not move, within one quantisation step
    // of the state it carried.
    let agreed = p.avatar_body_state().expect("avatar to snapshot");
    let pose = p
        .avatar_position()
        .expect("avatar before the included snapshot");
    rec(&mut p, &snap(101, 30, avatar, agreed, Vec::new()));
    assert_eq!(
        p.reconciled_tick(),
        Some(101),
        "included snapshot did not reconcile"
    );
    assert_eq!(
        p.avatar_position(),
        Some(pose),
        "agreeing snapshot moved the pose"
    );
    let off = (pose - agreed.position()).length();
    assert!(
        off < 1.0 / creeer_net::quant::POSITION_SCALE,
        "pose {off} m from reconciled state (over a step)"
    );
    assert_eq!(
        p.corrections.count,
        count + 1,
        "agreeing snapshot not counted once"
    );
    assert_eq!(p.corrections.rewinds, rewinds, "agreeing snapshot rewound");
}

#[test]
fn an_agreeing_snapshot_applies_new_gas_and_load() {
    let (mut p, avatar, at) = staged();
    let kinds: BTreeMap<EntityId, Kind> = BTreeMap::new();
    let rec = |p: &mut super::Predicted, s: &Snapshot| p.reconcile(s, (avatar, &kinds), |_| None);
    rec(&mut p, &snap(90, 0, avatar, still_state(at), Vec::new()));
    assert_eq!(p.reconciled_tick(), Some(90), "staging at tick 90");
    for _ in 0..5 {
        p.input(DVec3::ZERO, false, DVec3::ZERO);
    }
    // The motion after input 5, quantised as a snapshot carries it: a snapshot with it agrees
    // (the fast path), however the mass fields changed since.
    let agreed = p.avatar_body_state().expect("avatar to snapshot");
    let (before, count, rewinds) = (p.avatar_mass(), p.corrections.count, p.corrections.rewinds);
    // Carried matter is carried mass (LAWS 3): +20 kg in the pockets, tank still full.
    p.set_load(20.0);
    rec(&mut p, &snap(91, 5, avatar, agreed, Vec::new()));
    let loaded = p.avatar_mass();
    assert!(
        (loaded - before - 20.0).abs() <= 1.0,
        "mass {before} -> {loaded} kg after load"
    );
    assert_eq!(
        p.corrections.count,
        count + 1,
        "agreeing snapshot not counted once"
    );
    assert_eq!(p.corrections.rewinds, rewinds, "agreeing snapshot rewound");
    assert_eq!(p.reconciled_tick(), Some(91));
    // The gas leg: burning 2 kg of the 3 kg tank (kg) lowers the carried mass by the same.
    p.set_gas(1.0);
    rec(&mut p, &snap(92, 5, avatar, agreed, Vec::new()));
    let gassed = p.avatar_mass();
    assert!(
        (gassed - loaded + 2.0).abs() <= 1.0,
        "mass {loaded} -> {gassed} kg after gas"
    );
    assert_eq!(
        p.corrections.count,
        count + 2,
        "second agreeing snapshot not counted"
    );
    assert_eq!(
        p.corrections.rewinds, rewinds,
        "second agreeing snapshot rewound"
    );
    assert_eq!(p.reconciled_tick(), Some(92));
}

#[test]
#[ignore = "slow: measures the corrections walking into crates and the client's cost"]
fn measure_walking_into_crates() {
    for (name, link) in [("lossless", None), ("slow, lossy", Some(slow()))] {
        for placement in 0..PLACEMENTS {
            let c = walk_into_crates(link, placement).clients[0].0.corrections();
            let each = c.replaying.as_secs_f64() * 1e3 / f64::from(c.count.max(1));
            eprintln!("{name} {placement}: {c:?}; {each:.3} ms a reconciliation");
        }
    }
}

impl super::Predicted {
    /// The bodies predicted with the avatar (for probes).
    pub(crate) fn nearby_count(&self) -> usize {
        self.nearby.len()
    }

    /// Which they are, with their speeds as predicted (m/s, rad/s) and whether asleep.
    pub(crate) fn nearby_motions(&self) -> Vec<(creeer_net::entity::EntityId, f64, f64, bool)> {
        (self.nearby.iter().zip(self.world.bodies.iter().skip(1)))
            .map(|(id, b)| {
                let s = &b.structure;
                let (v, w) = (s.velocity[0].length(), s.angular_velocity[0].length());
                (*id, v, w, b.sleep.asleep)
            })
            .collect()
    }

    /// The inputs not yet applied by the server (for probes).
    pub(crate) fn pending(&self) -> usize {
        self.log.pending().count()
    }

    /// The tick of the snapshot last set back to (for probes); none before the first.
    pub(crate) fn reconciled_tick(&self) -> Option<u32> {
        self.reconciled
    }

    /// The avatar body's mass (kg: dry mass, jetpack gas and load); 0 before it has come.
    pub(crate) fn avatar_mass(&self) -> f64 {
        self.world
            .bodies
            .first()
            .map_or(0.0, |b| b.structure.masses()[0])
    }

    /// The avatar body's own position (m, not as drawn); none before it has come.
    pub(crate) fn avatar_position(&self) -> Option<DVec3> {
        self.world.bodies.first().map(|b| b.structure.position[0])
    }

    /// The avatar body as a snapshot would carry it now, quantised (for probes).
    pub(crate) fn avatar_body_state(&self) -> Option<BodyState> {
        let b = self.world.bodies.first()?;
        let s = &b.structure;
        Some(BodyState::new(
            s.position[0],
            s.orientation[0],
            (s.velocity[0], s.angular_velocity[0]),
            b.sleep.asleep,
        ))
    }

    /// The bodies awake in the prediction world, the avatar's included (for probes).
    pub(crate) fn awake(&self) -> usize {
        self.world.bodies.iter().filter(|b| !b.sleep.asleep).count()
    }

    /// The bodies in the avatar's group in the last step, its own included (0: it slept).
    pub(crate) fn avatar_group(&self) -> usize {
        (self.world.groups())
            .find(|g| g.contains(&0))
            .map_or(0, <[usize]>::len)
    }
}
