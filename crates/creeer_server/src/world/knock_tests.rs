//! The spike two saw cuts leave at a gap's bottom, knocked off with the side of a file (ADR-0154;
//! the user, 2026-12-26: "we also need some way of knocking little pieces like here").

use super::super::pare::side_tests::gap_of;
use super::super::trees_tests::wait;
use super::*;
use crate::play::one_board::BoardSite;
use creeer_net::message::Target;
use std::time::Instant;

/// How far down the cuts went (m), and the scene's file.
const FAR: f64 = 0.108;
const FILE: usize = 3;

struct Knocker {
    w: ServerWorld,
    site: BoardSite,
    ada: EntityId,
    top: DVec3,
    worst: f64,
}

impl Knocker {
    fn before_the_gap() -> Self {
        let (w, site, ada) = gap_of(FAR, FILE);
        let (pos, turn) = w.piece_world_pose(site.board).expect("posed");
        let (lo, hi) = w.solids.bodies[&site.board].bounds().expect("solid");
        let top = pos + turn * DVec3::new(0.5 * (lo.x + hi.x), 0.5 * (lo.y + hi.y), hi.z);
        Self {
            w,
            site,
            ada,
            top,
            worst: 0.0,
        }
    }

    fn grams(&self) -> f64 {
        1e3 * self.w.solids.bodies[&self.site.board].mass()
    }

    /// How deep under the blank's edge its wood is, `x` from the gap's middle (m).
    fn deep(&self, x: f64) -> f64 {
        let cog = &self.site.cog;
        let (pos, turn) = (self.w.piece_world_pose(self.site.board)).expect("posed");
        let own = turn.conjugate();
        let from = self.top + cog.east * x + cog.up() * 0.01;
        let solid = &self.w.solids.bodies[&self.site.board];
        let hit = solid.raycast(own * (from - pos), own * -cog.up(), 0.4);
        hit.expect("wood under it").distance - 0.01
    }

    /// The file's side against the wood `x` from the gap's middle and so `deep`, going east.
    fn knocks(&mut self, (x, deep): (f64, f64), speed: f64, force: f64) {
        #[allow(clippy::cast_precision_loss)]
        let seen = self.w.tick as f64;
        let cog = &self.site.cog;
        let knock = Knock {
            target: Target {
                body: Some(self.site.board),
                at: self.top + cog.east * x - cog.up() * deep,
                seen,
            },
            way: cog.east,
            along: cog.north,
            speed,
            force,
        };
        let began = Instant::now();
        self.w.knock(self.ada, &knock).expect("knocked");
        wait(&mut self.w, self.ada, 1);
        self.worst = self.worst.max(began.elapsed().as_secs_f64() * 1e3);
    }
}

/// With the grain across it a spike goes at a push; along it, only its fine tip does.
#[test]
fn tick_budget_a_spike_is_knocked_off_a_gaps_floor_if_its_grain_is_short() {
    for short in [true, false] {
        let mut k = Knocker::before_the_gap();
        if !short {
            let turn = (k.w.piece_world_pose(k.site.board)).expect("posed").1;
            let up = turn.conjugate() * k.site.cog.up();
            let solid = (k.w.solids.bodies.get_mut(&k.site.board)).expect("solid");
            solid.grain = Some(up);
        }
        let (tip, whole) = (k.deep(0.0), k.grams());
        let teeth = [k.deep(-0.05), k.deep(0.05)];
        let near = (-1e-3, tip + 2e-3);
        k.knocks(near, 0.05, 1.0);
        assert!(whole - k.grams() < 0.05, "a pat took it off");
        // (The tooth beside the gap, a little under its corner: hard, and pushed.)
        k.knocks((0.032, 0.02), 3.0, carry::ASIDE_FORCE);
        assert!(whole - k.grams() < 0.05, "the tooth went");
        k.knocks(near, 0.0, carry::ASIDE_FORCE);
        let (went, lower) = (whole - k.grams(), k.deep(0.0) - tip);
        println!(
            "{} grain: {went:.2} g went, {:.1} mm of it, worst {:.2} ms",
            if short { "short" } else { "long" },
            1e3 * lower,
            k.worst
        );
        if short {
            assert!(lower > 0.012, "it stands there still");
            assert!(went > 0.4 && went < 2.0, "{went} g");
        } else {
            assert!(lower < 0.005, "{lower} m of long fibres broke");
        }
        for (x, was) in [-0.05, 0.05].into_iter().zip(teeth) {
            assert!((k.deep(x) - was).abs() < 1e-3, "a tooth is lower");
        }
        assert!(k.worst < 5.0, "budget: {} ms", k.worst);
    }
}
