//! A drawing taken in hand, laid on the blank and rubbed down as a client tells it (ADR-0148):
//! its lines are on the wood where the palm went, and nowhere else.

use super::super::tests::terrain;
use super::super::transfer_tests::pose;
use super::super::trees_tests::{put, wait};
use super::*;
use crate::play::cog::CogSite;
use crate::play::one_board::{BLANK, BLANK_MIDDLE, blank_world};
use creeer_building::bench::TOP_HEIGHT;
use creeer_building::radial_pattern::RadialPattern;
use creeer_net::message::{PatternPrint, Target};
use creeer_sim::solid::MARK_PRICK;

struct Bench {
    w: ServerWorld,
    ada: EntityId,
    cog: CogSite,
    blank: EntityId,
    sheet: EntityId,
    contour: Vec<[f64; 2]>,
}

/// Ada before the blank, a twelve-toothed wheel's drawing in her hands.
fn drawn() -> Bench {
    let (mut w, site) = blank_world(terrain());
    w.creative = true;
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(BLANK_MIDDLE.0, 0.0, -0.70));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    let p = RadialPattern::gear_guide(12);
    let contour = p.full_contour();
    let print = PatternPrint {
        name: p.name,
        kind: 0,
        symmetry: p.symmetry,
        pitch_radius: p.pitch_radius,
        bore_radius: p.bore_radius,
        thickness: p.thickness,
        points: p.sector_points,
        at: feet,
    };
    w.apply(&Command::PrintPattern(print), Some(ada))
        .expect("drawn");
    let sheet = w.carried(ada).expect("the drawing is in her hands");
    Bench {
        w,
        ada,
        cog: site.cog,
        blank: site.board,
        sheet,
        contour,
    }
}

impl Bench {
    /// Lays the drawing flat with its middle at `(x, z)` along and across the bench.
    fn lay(&mut self, (x, z): (f64, f64)) {
        self.w.let_go(self.ada);
        let up = self.cog.up();
        let at = self.cog.at(x, TOP_HEIGHT + BLANK.y + 0.0006, z);
        let turn = DQuat::from_rotation_arc(DVec3::Z, up);
        pose(&mut self.w, self.sheet, at, turn);
        wait(&mut self.w, self.ada, 60);
    }

    /// Her empty hand goes over `body`, a part every other tick; the longest tick (ms).
    fn rubs(&mut self, body: EntityId, way: &[(f64, f64)]) -> f64 {
        let up = self.cog.up();
        let mut worst = 0.0_f64;
        for two in way.windows(2) {
            let on = |(x, z): (f64, f64)| self.cog.at(x, TOP_HEIGHT + BLANK.y + 0.001, z);
            #[allow(clippy::cast_precision_loss)]
            let seen = self.w.tick as f64;
            let stroke = Stroke {
                target: Target {
                    body: Some(body),
                    at: on(two[1]),
                    seen,
                },
                into: -up,
                along: self.cog.north,
                travel: 0.0,
                swept: on(two[1]) - on(two[0]),
                narrow: false,
            };
            let from = std::time::Instant::now();
            self.w
                .apply(&Command::Stroke(stroke), Some(self.ada))
                .unwrap_or_else(|why| assert_ne!(body, self.sheet, "{why}"));
            worst = worst.max(from.elapsed().as_secs_f64() * 1e3);
            wait(&mut self.w, self.ada, 2);
        }
        worst
    }

    fn marks(&self) -> &[Mark] {
        &self.w.solids.bodies[&self.blank].marks
    }

    /// A mark's place on the drawing.
    fn on_sheet(&self, p: DVec3) -> DVec3 {
        let (at, turn) = self.w.piece_world_pose(self.blank).expect("the blank");
        let (sheet, turned) = self.w.piece_world_pose(self.sheet).expect("the sheet");
        turned.conjugate() * (at + turn * p - sheet)
    }
}

/// To and fro over a square about the blank's middle, two centimetres at a time.
fn all_over() -> Vec<(f64, f64)> {
    let (x, z) = BLANK_MIDDLE;
    let row = |k: i32| {
        let across = z - 0.15 + 0.05 * f64::from(k);
        let along = (0..=15).map(move |j| 0.02 * f64::from(j) - 0.15);
        let to = if k % 2 == 0 { 1.0 } else { -1.0 };
        along.map(move |a| (x + to * a, across))
    };
    (0..=6).flat_map(row).collect()
}

/// All of the wheel's outline is on the wood, line on line, its middle pricked.
#[test]
fn a_drawing_rubbed_all_over_is_on_the_wood() {
    let mut b = drawn();
    b.lay(BLANK_MIDDLE);
    let worst = b.rubs(b.sheet, &all_over());
    println!("{} marks; worst {worst:.2} ms", b.marks().len());
    let hole = RadialPattern::gear_guide(12).bore_radius;
    let n = b.contour.len();
    let line = |k: usize| {
        let at = |k: usize| DVec3::new(b.contour[k % n][0], b.contour[k % n][1], 0.0);
        (at(k), at(k + 1))
    };
    let whole: f64 = (0..n).map(|k| (line(k).1 - line(k).0).length()).sum();
    let drawn: f64 = b.marks().iter().map(|m| (m.b - m.a).length()).sum();
    let whole = whole + std::f64::consts::TAU * hole;
    assert!((drawn / whole - 1.0).abs() < 0.01, "{drawn} m of {whole} m");
    for m in b.marks().iter().filter(|m| m.style != MARK_PRICK) {
        let mid = b.on_sheet(m.midpoint()) * DVec3::new(1.0, 1.0, 0.0);
        let off = (0..n).map(|k| {
            let (a, c) = line(k);
            let long = c - a;
            let share = (mid - a).dot(long) / long.length_squared();
            (mid - a - long * share.clamp(0.0, 1.0)).length()
        });
        let off = off.fold((mid.length() - hole).abs(), f64::min);
        assert!(off < 3e-4, "a line {off} m beside the drawn one");
    }
    let pricks = b.marks().iter().filter(|m| m.style == MARK_PRICK).count();
    assert_eq!(pricks, 1);
    assert!(b.marks().len() < 2 * n + 64, "{} marks", b.marks().len());
    // Again, and nothing is there twice.
    let before = b.marks().len();
    b.rubs(b.sheet, &all_over());
    assert_eq!(b.marks().len(), before);
    // And the sheet shows where the hand has been.
    let smudge = |m: &&Mark| m.style == MARK_SMUDGE;
    let sheet = &b.w.solids.bodies[&b.sheet].marks;
    let smudged: f64 = (sheet.iter().filter(smudge))
        .map(|m| (m.b - m.a).length())
        .sum();
    assert!((smudged / drawn - 1.0).abs() < 0.01, "{smudged} m smudged");
}

/// Where the palm did not go there is no line, and past the wood's edge none either.
#[test]
fn only_what_was_rubbed_and_lies_on_wood_comes_off() {
    let mut b = drawn();
    let (x, z) = BLANK_MIDDLE;
    b.lay((x + 0.10, z));
    b.rubs(b.sheet, &[(x + 0.12, z - 0.10), (x + 0.14, z - 0.12)]);
    assert!(!b.marks().is_empty(), "nothing came off");
    let (at, turn) = b.w.piece_world_pose(b.blank).expect("the blank");
    for m in b.marks() {
        assert!(
            (m.midpoint().y - 0.5 * BLANK.y).abs() < 1e-6,
            "off its face"
        );
        let p = at + turn * m.midpoint() - b.cog.at(x, TOP_HEIGHT + BLANK.y, z);
        let (east, north) = (p.dot(b.cog.east), p.dot(b.cog.north));
        assert!(east > 0.07 && north < -0.05, "a line at {east}, {north}");
        assert!(east <= 0.5 * BLANK.x + 1e-6, "a line off the wood");
    }
}

/// The bare wood rubbed by hand, or a drawing with nothing under it, gives nothing.
#[test]
fn nothing_comes_of_rubbing_where_nothing_is_drawn() {
    let mut b = drawn();
    b.w.let_go(b.ada);
    let aside = b.cog.at(-0.45, TOP_HEIGHT + 0.2, 0.0);
    pose(&mut b.w, b.sheet, aside, DQuat::IDENTITY);
    b.rubs(b.blank, &all_over());
    assert!(b.marks().is_empty());
}

/// With a tool in hand it is that which goes over the sheet, not the palm.
#[test]
fn a_full_hand_rubs_nothing() {
    let mut b = drawn();
    b.lay(BLANK_MIDDLE);
    let knife =
        b.w.ids()
            .iter()
            .copied()
            .find(|id| b.w.items.bodies.get(id).is_some_and(|i| i.mass() < 0.5) && *id != b.sheet);
    let i = b.w.index(knife.expect("a tool")).expect("a body");
    let at = b.w.world.bodies[i].structure.position[0];
    b.w.take_hold(b.ada, (i, 0), at).expect("takes it");
    b.rubs(b.sheet, &all_over());
    assert!(b.marks().is_empty());
}

/// The bench as it comes, then rubbed for some seconds, then left.
#[test]
fn tick_budget_a_drawing_rubbed_down() {
    use crate::world::bench_cost_tests::{timed, within_budget};
    let mut b = drawn();
    b.lay(BLANK_MIDDLE);
    let told = b.rubs(b.sheet, &all_over());
    println!("a part told {told:.2} ms at most");
    assert!(told < 5.0, "{told} ms");
    let mut rest = Vec::new();
    (0..60).for_each(|_| timed(&mut b.w, b.ada, &mut rest));
    within_budget("rubbed", rest);
}
