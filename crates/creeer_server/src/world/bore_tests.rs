//! A hole bored with a brace through the blank as it stands in the vice (ADR-0157).

use super::*;
use crate::play::one_board::{BLANK, BoardSite, blank_world};
use crate::play::scenes::terrain;
use crate::world::bench_cost_tests::within_budget;
use crate::world::trees_tests::{put, wait};
use crate::world::vice::tests::stood;
use creeer_net::message::Target;
use std::time::Instant;

/// The brace among the scene's tools, and how it is turned (turns a second).
const BRACE: usize = 4;
const TURNS: f64 = 1.5;

struct Borer {
    w: ServerWorld,
    site: BoardSite,
    ada: EntityId,
    /// The way in, and how long each stroke and tick took (ms).
    into: DVec3,
    /// The bit is in the wood and was not taken out since.
    stays: bool,
    took: Vec<f64>,
}

impl Borer {
    fn before_the_blank() -> Self {
        let (w, site) = stood(0.0);
        let into = site.cog.north;
        Self::at(w, site, into)
    }

    fn at(mut w: ServerWorld, site: BoardSite, into: DVec3) -> Self {
        let ada = w.avatar_of("ada");
        let feet = w.ground_under(site.cog.at(0.12, 0.0, -0.95));
        put(&mut w, ada, feet);
        wait(&mut w, ada, 30);
        let i = w.index(site.tools[BRACE]).expect("the brace");
        let on = w.world.bodies[i].structure.position[0];
        w.take_hold(ada, (i, 0), on).expect("takes the brace");
        wait(&mut w, ada, 60);
        Self {
            w,
            site,
            ada,
            into,
            stays: false,
            took: Vec::new(),
        }
    }

    fn blank(&self) -> &creeer_sim::solid::SolidBody {
        &self.w.solids.bodies[&self.site.board]
    }

    /// `off` from the blank's middle on its near face, to the right and up (the world).
    fn face(&self, off: (f64, f64)) -> DVec3 {
        let (pos, turn) = self.w.piece_world_pose(self.site.board).expect("posed");
        let (lo, hi) = self.blank().bounds().expect("solid");
        let cog = &self.site.cog;
        let middle = pos + turn * ((lo + hi) * 0.5);
        middle - self.into * (0.5 * BLANK.y) + cog.east * off.0 + cog.up() * off.1
    }

    fn took(&mut self, began: Instant) {
        self.took.push(began.elapsed().as_secs_f64() * 1e3);
    }

    /// Turns the crank for `ticks` with the bit set at `on`.
    fn turns(&mut self, on: DVec3, ticks: u32) {
        for t in 0..ticks {
            if t % 3 == 0 {
                #[allow(clippy::cast_precision_loss)]
                let seen = self.w.tick as f64;
                let stroke = Stroke {
                    target: Target {
                        body: Some(self.site.board),
                        at: on,
                        seen,
                    },
                    into: self.into,
                    along: self.into.any_orthonormal_vector(),
                    travel: TAU * 0.11 * TURNS * 3.0 * DT,
                    swept: if self.stays { DVec3::ZERO } else { self.into },
                    narrow: false,
                };
                let began = Instant::now();
                self.w.stroke(self.ada, &stroke).expect("bores");
                self.stays = true;
                self.took(began);
            }
            let began = Instant::now();
            wait(&mut self.w, self.ada, 1);
            self.took(began);
        }
    }

    /// How deep the wood lies behind the near face at `at`, if there is any (m).
    fn deep(&self, at: DVec3) -> Option<f64> {
        let (pos, turn) = self.w.piece_world_pose(self.site.board).expect("posed");
        let own = turn.conjugate();
        let from = at - self.into * 0.02;
        let hit = (self.blank()).raycast(own * (from - pos), own * self.into, 0.1)?;
        Some(hit.distance - 0.02)
    }
}

#[test]
fn a_brace_bores_a_round_hole_right_through() {
    for off in [(0.0, 0.05), (0.04, 0.02)] {
        let mut b = Borer::before_the_blank();
        let (on, was) = (b.face(off), b.blank().mass());
        assert!(b.deep(on).is_some_and(|d| d.abs() < 1e-6));
        let mut ticks = 0;
        while b.deep(on).is_some() {
            b.turns(on, 6);
            ticks += 6;
            assert!(ticks < 60 * 20, "still {:?} deep", b.deep(on));
        }
        let took = f64::from(ticks) * DT;
        println!(
            "{off:?}: through in {took:.2} s, {} cells",
            b.blank().cells().len()
        );
        // (Its screw and the board's thickness, a turn 4 mm.)
        let turns = took * TURNS;
        assert!((6.0..11.0).contains(&turns), "{turns} turns");
        let (east, up) = (b.site.cog.east, b.site.cog.up());
        for k in 0..32 {
            let way = f64::from(k) * TAU / 32.0;
            let out = east * creeer_math::det::cos(way) + up * creeer_math::det::sin(way);
            assert_eq!(b.deep(on + out * 0.0115), None, "wood in the hole at {k}");
            let by = b.deep(on + out * 0.0132);
            assert!(
                by.is_some_and(|d| d.abs() < 1e-5),
                "{by:?} beside it at {k}"
            );
        }
        // (As round as sixteen sides are.)
        let area = 8.0 * 0.0125 * 0.0125 * creeer_math::det::sin(TAU / 16.0);
        let hole = area * BLANK.y * b.blank().density;
        let gone = was - b.blank().mass();
        assert!((gone / hole - 1.0).abs() < 1e-3, "{gone} kg of {hole}");
        assert!(b.w.in_vice(b.site.board));
        assert_eq!(b.blank().components_with_law(None).len(), 1);
    }
}

/// Taken out and set in its hole again, not quite in its middle, it goes on there: nothing is cut
/// beside it (it nicked the blank's edge: slivers of the walls went as far as that).
#[test]
fn taken_out_and_set_in_again_it_goes_on_in_the_same_hole() {
    let mut b = Borer::before_the_blank();
    let (on, was) = (b.face((0.0, 0.05)), b.blank().mass());
    // (Told of by a client, no way is quite square to the wood.)
    b.into = (b.into + b.site.cog.east * 1e-4 + b.site.cog.up() * 2e-4).normalize();
    b.turns(on, 180);
    let deep = b.deep(on).expect("wood");
    assert!((0.005..0.018).contains(&deep), "{deep} m deep");
    let ada = b.ada;
    wait(&mut b.w, ada, 60);
    b.stays = false;
    let on = on + b.site.cog.east * 0.004 - b.site.cog.up() * 0.002;
    b.into = (b.into + b.site.cog.east * 2e-4 - b.site.cog.up() * 1e-4).normalize();
    b.turns(on, 420);
    assert_eq!(b.deep(b.face((0.0, 0.05))), None);
    let area = 8.0 * 0.0125 * 0.0125 * creeer_math::det::sin(TAU / 16.0);
    let gone = (was - b.blank().mass()) / (area * BLANK.y * b.blank().density);
    println!("{gone} of a hole went, {} cells", b.blank().cells().len());
    assert!((gone - 1.0).abs() < 1e-3, "{gone} of a hole went");
    assert_eq!(b.blank().cells().len(), 16);
}

/// Lying loose on the bench the blank goes round with the bit, about it and no faster than it; it
/// is bored all the same, in one place, and the player hears what is wrong.
#[test]
fn a_loose_board_goes_round_with_the_bit() {
    let (w, site) = blank_world(terrain());
    let into = -site.cog.up();
    let mut b = Borer::at(w, site, into);
    let (pos, turn) = b.w.piece_world_pose(b.site.board).expect("posed");
    let own = DVec3::new(0.05, 0.5 * BLANK.y, 0.04);
    b.w.take_notes();
    let (start, mut worst) = (pos + turn * own, 0.0f64);
    // (The player sees it where it was some ticks ago.)
    let mut seen = std::collections::VecDeque::from([start; 3]);
    for k in 0..200 {
        if k == 60 {
            // (The player's computer stands still for a third of a second.)
            let ada = b.ada;
            wait(&mut b.w, ada, 20);
        }
        let (pos, turn) = b.w.piece_world_pose(b.site.board).expect("posed");
        seen.push_back(pos + turn * own);
        b.turns(seen.pop_front().expect("seen"), 3);
        worst = worst.max(b.w.spins(b.site.board, into));
    }
    assert!((2.0..1.05 * TAU * TURNS).contains(&worst), "{worst} rad/s");
    let (pos, turn) = b.w.piece_world_pose(b.site.board).expect("posed");
    let off = (pos + turn * own - start).length();
    println!("{off} m off, {worst} rad/s");
    // (Its corners meet what lies about, and that jerks it from the hands.)
    assert!(off < 0.12, "the hole is {off} m from where it was");
    // (One hole through it, however it went round meanwhile.)
    assert_eq!(b.blank().cells().len(), 16);
    let told = b.w.take_notes();
    assert!(
        told.iter()
            .any(|(who, n)| *who == b.ada && n.contains("hold it fast"))
    );
}

/// Boring keeps the tick well within its time (G2.11: 5 ms on the machine it is played on).
#[test]
fn tick_budget_a_hole_bored() {
    let mut b = Borer::before_the_blank();
    let on = b.face((0.02, 0.03));
    b.turns(on, 360);
    assert_eq!(b.deep(on), None);
    within_budget("boring", b.took);
}
