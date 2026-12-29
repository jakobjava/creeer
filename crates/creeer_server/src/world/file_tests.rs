//! A file on what two saw cuts that cross leave standing at a gap's bottom (ADR-0151; the user,
//! 2026-12-26: "we also need some way of knocking little pieces like here (or a file)").

use super::super::pare::side_tests::{LEANS, SIDE, gap_of};
use super::super::trees_tests::wait;
use super::*;
use crate::play::one_board::{BLANK, BoardSite};
use creeer_math::det;
use creeer_net::message::Target;
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidBase, SolidCut};
use std::time::Instant;

/// How far down the cuts went (m), and the scene's file.
const FAR: f64 = 0.108;
const FILE: usize = 3;
const WIDE: f64 = 5.0e-3;

struct Filer {
    w: ServerWorld,
    site: BoardSite,
    ada: EntityId,
    /// The middle of the blank's top edge as it was, and the longest a stroke or a tick took (ms).
    top: DVec3,
    worst: f64,
}

impl Filer {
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

    fn mass(&self) -> f64 {
        self.w.solids.bodies[&self.site.board].mass()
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

    /// The file held level across the blank at `x`, drawn 15 mm; pressed down.
    fn files(&mut self, x: f64) {
        #[allow(clippy::cast_precision_loss)]
        let seen = self.w.tick as f64;
        let cog = &self.site.cog;
        let stroke = Stroke {
            target: Target {
                body: Some(self.site.board),
                at: self.top + cog.east * x - cog.up() * self.deep(x),
                seen,
            },
            into: -cog.up(),
            along: cog.north,
            travel: 0.015,
            swept: DVec3::ZERO,
            narrow: true,
        };
        let began = Instant::now();
        self.w.stroke(self.ada, &stroke).expect("filed");
        wait(&mut self.w, self.ada, 1);
        self.worst = self.worst.max(began.elapsed().as_secs_f64() * 1e3);
    }
}

/// Gone to and fro over it, the spike goes and the floor is flat; the teeth beside it stay.
#[test]
fn tick_budget_a_file_takes_the_spike_off_a_gaps_floor() {
    let mut f = Filer::before_the_gap();
    let meet = SIDE / det::tan(LEANS);
    let floor = FAR * det::sin_cos(LEANS).1;
    let (spike, before) = (f.deep(0.0), f.mass());
    println!("cuts meet {meet:.4} m down, end {floor:.4}; the spike's tip {spike:.4}");
    assert!(floor - spike > 0.010, "no spike there: {spike} of {floor}");
    let teeth = [f.deep(-0.05), f.deep(0.05)];
    let density = f.w.solids.bodies[&f.site.board].density;
    let mut travel = 0.0;
    let mut at = Vec::new();
    for k in 0..1200_u32 {
        // (Over 5 mm to and fro, as a hand wanders.)
        let phase = f64::from(k % 40) / 40.0;
        let x = 5e-3 * (4.0 * (phase - 0.5).abs() - 1.0) * 0.5;
        if f.deep(0.0) >= floor - 1e-3 {
            break;
        }
        f.files(x);
        travel += 0.015;
        if k % 100 == 0 {
            at.push((1e3 * f.deep(0.0)).round());
        }
    }
    let gone = before - f.mass();
    let cells = f.w.solids.bodies[&f.site.board].cells().len();
    let heights: Vec<f64> = (-3..=3).map(|k| f.deep(1.2e-3 * f64::from(k))).collect();
    let flat = heights.iter().fold(f64::MIN, |a, b| a.max(*b))
        - heights.iter().fold(f64::MAX, |a, b| a.min(*b));
    println!(
        "{travel:.1} m of strokes, {:.2} g gone, floor within {:.2} mm, {cells} cells, worst {:.2} ms; tip {at:?} mm",
        1e3 * gone,
        1e3 * flat,
        f.worst
    );
    assert!(f.deep(0.0) >= floor - 1e-3, "it stands there still");
    assert!(flat < 1.2e-3, "the floor {heights:?}");
    // (No more than what is under the file as it goes, from the spike's tip down.)
    let most = (WIDE + 5e-3) * BLANK.y * (floor - spike + 1e-3) * density;
    assert!(gone > 0.0 && gone < most, "{gone} kg of {most}");
    for (x, was) in [(-0.05, teeth[0]), (0.05, teeth[1])] {
        // (The bench under it gives by a micrometre.)
        let off = f.deep(x) - was;
        println!("tooth at {x}: {off:e} m");
        assert!(off.abs() < 1e-5, "a tooth was filed: {off} m");
    }
    assert_eq!(f.w.solids.bodies.len(), 1, "it came apart");
    assert!(cells < 64, "{cells} cells");
    #[cfg(not(debug_assertions))]
    assert!(f.worst < 5.0, "{:.2} ms", f.worst);
}

/// Two cuts that cross leave no floor. Stood along either side on its edge and pressed down into the
/// corner, a file makes one square to that side, right up to it, and the side stays as it was sawn.
/// (Turned onto its edge it sawed a slot into the tooth; seen in a film, 2026-12-29.)
#[test]
fn tick_budget_a_file_pressed_down_a_side_clears_the_corner_at_its_foot() {
    /// How near the side its middle is (m).
    const OFF: f64 = 0.5 * WIDE + 0.2e-3;
    let mut f = Filer::before_the_gap();
    let (s, k) = det::sin_cos(LEANS);
    let cog = f.site.cog.clone();
    let (up, east) = (cog.up(), cog.east);
    for side in [-1.0, 1.0] {
        // Down the side, and off it into the gap.
        let into = -up * k - east * (side * s);
        let off = up * s - east * (side * k);
        let feels = |f: &Filer, from: DVec3, way: DVec3| {
            let (pos, turn) = (f.w.piece_world_pose(f.site.board)).expect("posed");
            let own = turn.conjugate();
            let solid = &f.w.solids.bodies[&f.site.board];
            (solid.raycast(own * (from - pos), own * way, 0.3)).map_or(f64::MAX, |hit| hit.distance)
        };
        // (Where the side is, half way down.)
        let from = f.top - up * 0.04;
        let half = from + east * (side * feels(&f, from, east * side));
        let foot = |f: &Filer, x: f64| feels(f, half + off * x, into);
        let highest = |f: &Filer| {
            let row = |r: i32| foot(f, OFF + 0.2 * WIDE * f64::from(r));
            (-2..=2).map(row).fold(f64::MAX, f64::min)
        };
        let walls =
            |f: &Filer| [0.0, 0.01, 0.02].map(|x| feels(f, half + off * 0.004 + into * x, -off));
        // (The saw's cut goes on beside the side: to its end what stands beside it has to go.)
        let (first, sawn, before) = (highest(&f), foot(&f, 0.4e-3), walls(&f));
        let mut strokes = 0;
        while highest(&f) < sawn - 0.3e-3 {
            strokes += 1;
            assert!(strokes < 1500, "no deeper than {} m", highest(&f) - first);
            #[allow(clippy::cast_precision_loss)]
            let seen = f.w.tick as f64;
            let stroke = Stroke {
                target: Target {
                    body: Some(f.site.board),
                    at: half + off * OFF + into * highest(&f),
                    seen,
                },
                into,
                along: cog.north,
                travel: 0.015,
                swept: DVec3::ZERO,
                narrow: true,
            };
            let began = Instant::now();
            f.w.stroke(f.ada, &stroke).expect("filed");
            wait(&mut f.w, f.ada, 1);
            f.worst = f.worst.max(began.elapsed().as_secs_f64() * 1e3);
        }
        // (From just beside the side to the file's other edge.)
        let floor = [0.4e-3, 1.5e-3, 2.7e-3, 4.0e-3, 5.0e-3].map(|x| foot(&f, x));
        let flat = floor.iter().fold(f64::MIN, |a, b| a.max(*b))
            - floor.iter().fold(f64::MAX, |a, b| a.min(*b));
        let (after, cells) = (walls(&f), f.w.solids.bodies[&f.site.board].cells().len());
        println!(
            "side {side}: {strokes} strokes, {first:.4} to {sawn:.4} m; floor within {:.2} mm; side {before:.5?} -> {after:.5?} m; {cells} cells, worst {:.2} ms",
            1e3 * flat,
            f.worst
        );
        assert!(flat < 0.6e-3, "the corner's floor {floor:.5?}");
        for (was, is) in before.iter().zip(after) {
            assert!((is - was).abs() < 0.25e-3, "the side was filed: {was} {is}");
        }
        assert!(cells < 64, "{cells} cells");
    }
    assert_eq!(f.w.solids.bodies.len(), 1, "it came apart");
    #[cfg(not(debug_assertions))]
    assert!(f.worst < 5.0, "{:.2} ms", f.worst);
}

/// Over a cleft narrower than it is, its middle over nothing, a file rubs down both sides.
/// (Its middle line met no wood, and it took none; seen 2026-12-26.)
#[test]
fn a_file_over_a_narrow_cleft_files_both_its_sides() {
    let mut f = Filer::before_the_gap();
    // (Where the cuts cross the gap is a kerf wide: over that it rests on both sides.)
    let side = |f: &Filer, x: f64| f.deep(x);
    let rests = side(&f, -2.4e-3).min(side(&f, 2.4e-3));
    let before = f.mass();
    for _ in 0..200 {
        #[allow(clippy::cast_precision_loss)]
        let seen = f.w.tick as f64;
        let cog = &f.site.cog;
        let stroke = Stroke {
            target: Target {
                body: Some(f.site.board),
                at: f.top - cog.up() * rests,
                seen,
            },
            into: -cog.up(),
            along: cog.north,
            travel: 0.015,
            swept: DVec3::ZERO,
            narrow: true,
        };
        f.w.stroke(f.ada, &stroke).expect("filed");
        wait(&mut f.w, f.ada, 1);
    }
    let gone = before - f.mass();
    println!("rested {rests:.4} m down; {:.3} g gone", 1e3 * gone);
    assert!(gone > 1e-4, "it took {gone} kg");
}

/// Over the seam between the board and a wedge sawn out of it that lies there still, the file works
/// on the one it is told, though its middle is over the other or over nothing.
/// (It took nothing, and nothing was said; seen 2026-12-26.)
#[test]
fn a_file_over_a_seam_files_what_is_beside_its_middle() {
    let mut f = Filer::before_the_gap();
    let surface = FaceSurface::CutWood;
    let half = 0.5 * BLANK;
    let block = SolidBase::Box { half, surface };
    let mut blank = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
    for side in [-1.0, 1.0] {
        let (s, c) = det::sin_cos(-side * LEANS);
        let (into, normal) = (DVec3::new(s, 0.0, -c), DVec3::new(c, 0.0, s));
        let point = DVec3::new(side * SIDE, 0.0, half.z);
        blank.apply(SolidCut::Kerf {
            point,
            normal,
            kerf: 0.0022,
            extent: PlaneExtent {
                center: point + into * 0.045,
                along: into,
                half_along: 0.047,
                across: DVec3::Y,
                half_across: 0.013,
            },
            surface,
        });
    }
    f.w.commit_solid(f.site.board, blank, None);
    wait(&mut f.w, f.ada, 60);
    let ids: Vec<EntityId> = f.w.solids.bodies.keys().copied().collect();
    assert_eq!(ids.len(), 2, "no wedge");
    for id in ids {
        let before = f.w.solids.bodies[&id].mass();
        for _ in 0..60 {
            #[allow(clippy::cast_precision_loss)]
            let seen = f.w.tick as f64;
            let cog = &f.site.cog;
            let stroke = Stroke {
                target: Target {
                    body: Some(id),
                    at: f.top + cog.east * SIDE,
                    seen,
                },
                into: -cog.up(),
                along: cog.north,
                travel: 0.015,
                swept: DVec3::ZERO,
                narrow: true,
            };
            f.w.stroke(f.ada, &stroke).expect("filed");
            wait(&mut f.w, f.ada, 1);
        }
        let gone = before - f.w.solids.bodies[&id].mass();
        println!("{id:?}: {:.3} g gone", 1e3 * gone);
        if before < 0.1 {
            // (All of the wedge that is under it, its side slanting back below.)
            let wide = 0.5 * WIDE - 0.5 * 0.0022 / det::sin_cos(LEANS).1;
            let under = 0.5 * wide * wide / det::tan(LEANS) * BLANK.y;
            let share = gone / (under * f.w.solids.bodies[&id].density);
            assert!((share - 1.0).abs() < 0.15, "{share} of what is under it");
        }
        assert!(gone > 0.0, "it took none of {id:?}");
    }
}

/// Flat on a tooth's side in the gap the file takes wood off that side and nowhere else, over its
/// broad side's width; on its edge there it takes a narrower strip, deeper. (The user, 2026-12-28:
/// "the flat and broad side should be facing the wood"; ADR-0155.)
#[test]
fn tick_budget_a_file_flat_on_a_tooths_side_files_that_side_only() {
    let mut deeper = Vec::new();
    for (narrow, wide) in [(false, 0.015), (true, 0.005)] {
        let mut f = Filer::before_the_gap();
        let cog = &f.site.cog;
        let face = |side: f64, down: f64| {
            let (s, c) = det::sin_cos(-side * LEANS);
            let on = f.top
                + cog.east * (side * (SIDE + 0.5 * 0.0022 / c))
                + (cog.east * s - cog.up() * c) * down;
            (on, (cog.east * c + cog.up() * s) * side)
        };
        let (left, right) = (face(1.0, 0.035), face(-1.0, 0.035));
        let (along, down) = (cog.north, face(1.0, 0.036).0 - left.0);
        let down = down.normalize();
        // (How far the wood is behind the place it was in, m.)
        let gone_at = |w: &ServerWorld, (on, into): (DVec3, DVec3), off: f64| {
            let (pos, turn) = w.piece_world_pose(f.site.board).expect("posed");
            let own = turn.conjugate();
            let from = own * (on + down * off - into * 4e-3 - pos);
            let hit = w.solids.bodies[&f.site.board].raycast(from, own * into, 0.05);
            hit.expect("wood there").distance - 4e-3
        };
        let first = [left, right].map(|p| gone_at(&f.w, p, 0.0));
        assert!(
            first.iter().all(|d| d.abs() < 1e-4),
            "no side there: {first:?}"
        );
        let before = f.mass();
        let (mut was, mut seen) = (before, 0);
        for _ in 0..150 {
            #[allow(clippy::cast_precision_loss)]
            let stroke = Stroke {
                target: Target {
                    body: Some(f.site.board),
                    at: left.0 + left.1 * gone_at(&f.w, left, 0.0),
                    seen: f.w.tick as f64,
                },
                into: left.1,
                along,
                travel: 0.015,
                swept: DVec3::ZERO,
                narrow,
            };
            let began = Instant::now();
            f.w.stroke(f.ada, &stroke).expect("filed");
            wait(&mut f.w, f.ada, 1);
            f.worst = f.worst.max(began.elapsed().as_secs_f64() * 1e3);
            let is = f.mass();
            seen += u32::from(is < was);
            was = is;
        }
        // (2.25 m: some fifteen strokes of a hand, each of which is seen to take something.)
        println!("{seen} times it took wood");
        assert!(seen >= 15, "wood went only {seen} times");
        let taken = |off: f64| gone_at(&f.w, left, off);
        let (middle, inside, outside) = (taken(0.0), taken(0.4 * wide), taken(0.5 * wide + 1e-3));
        println!(
            "{:.0} mm wide: {:.2} g, {:.2} mm deep, {:.2} at its edge, {:.2} past it, worst {:.2} ms",
            1e3 * wide,
            1e3 * (before - f.mass()),
            1e3 * middle,
            1e3 * inside,
            1e3 * outside,
            f.worst
        );
        assert!(middle > 3e-4 && (inside - middle).abs() < 1e-4, "not flat");
        assert!(outside.abs() < 1e-4, "it filed beside itself: {outside}");
        assert!(gone_at(&f.w, right, 0.0).abs() < 1e-4, "the other side too");
        assert_eq!(f.w.solids.bodies.len(), 1, "it came apart");
        #[cfg(not(debug_assertions))]
        assert!(f.worst < 5.0, "{:.2} ms", f.worst);
        deeper.push(middle);
    }
    let times = deeper[1] / deeper[0];
    assert!(
        (times - 3.0).abs() < 0.3,
        "{times} times as deep on its edge"
    );
}

#[path = "file_beside_tests.rs"]
mod beside;
