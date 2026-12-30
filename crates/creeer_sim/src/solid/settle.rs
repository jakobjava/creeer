//! What a cut leaves too small to be a cell of its own (rule g, ADR-0057, ADR-0150).

use super::clip::ConvexCell;
use super::ops::SLIVER_VOL;
use super::shapes::{but, merged};
use super::{Shape, SolidBody};

/// A film, its volume over its largest face less than this (m), is gone; and fuzz, thinner than that,
/// if nothing hangs on it.
const FILM: f64 = 1e-4;
const FUZZ: f64 = 5e-4;
/// As good as nothing (m).
const FLAT: f64 = 2e-6;
/// What a crumb hangs on by less than this (m2) it touches along an edge, or a rounding does.
const EDGE: f64 = 1e-10;
/// A film touched on more than so many times its largest face has others on both sides.
const BOTH: f64 = 1.1;

impl SolidBody {
    /// A built member is as strong all along as its thinnest place, so what a saw leaves of one
    /// does not hang by less than a sliver, as after any other cut. Returns the volume gone (m³).
    pub fn settle_member(&mut self) -> f64 {
        let Shape::Cells(cells) = &self.shape else {
            return 0.0;
        };
        let (before, mut cells) = (self.volume(), cells.to_vec());
        settle_slivers(&mut cells, &[]);
        self.shape = Shape::Cells(cells.into());
        self.severed.clear();
        self.prune_marks();
        self.prune_shaved();
        (before - self.volume()).max(0.0)
    }
}

/// Rule (g): cells under [`SLIVER_VOL`] merge into a convex face-neighbour
/// (first in index order, deterministic) or leave as dust, but for those that were there
/// before the cut (`was`). Dropped volume is inside the caller's removed accounting, so
/// mass is conserved.
pub(super) fn settle_slivers(cells: &mut Vec<ConvexCell>, was: &[ConvexCell]) {
    let mut i = 0;
    while i < cells.len() && cells.len() > 1 {
        if cells[i].volume >= SLIVER_VOL || was.contains(&cells[i]) {
            i += 1;
            continue;
        }
        let found = (0..cells.len()).filter(|&j| j != i).find_map(|j| {
            let (a, b) = if i < j { (i, j) } else { (j, i) };
            merged(&cells[a], &cells[b], but(cells, (a, b))).map(|whole| (a, b, whole))
        });
        match found {
            Some((a, b, whole)) => {
                cells[a] = whole;
                cells.remove(b);
            }
            None => {
                cells.remove(i);
            }
        }
    }
}

/// The same after a hand's cut, which takes only what it went over: what cannot merge stays, however
/// small, as long as it hangs on the rest; films and loose crumbs leave as chips. (The last that
/// held a sawn wedge went as dust, and it fell with millimetres left to saw.)
///
/// With `skin` what is thin stays as well: the last of a hole's floor is held all round.
pub(super) fn settle_fine(cells: &mut Vec<ConvexCell>, skin: bool) {
    settle_films(cells, FILM, if skin { FILM } else { FUZZ });
}

/// The same after a shaving (ADR-0160): films lie on the floor it leaves, held all over, and stay.
pub(super) fn settle_shaving(cells: &mut Vec<ConvexCell>) {
    settle_films(cells, FLAT, FLAT);
}

fn settle_films(cells: &mut Vec<ConvexCell>, film: f64, fuzz: f64) {
    let mut i = 0;
    while i < cells.len() && cells.len() > 1 {
        if cells[i].volume >= SLIVER_VOL {
            i += 1;
            continue;
        }
        let found = (0..cells.len()).filter(|&j| j != i).find_map(|j| {
            let (a, b) = if i < j { (i, j) } else { (j, i) };
            merged(&cells[a], &cells[b], but(cells, (a, b))).map(|whole| (a, b, whole))
        });
        if let Some((a, b, whole)) = found {
            cells[a] = whole;
            cells.remove(b);
        } else if thick(&cells[i]) < film
            && !(film <= FLAT && lies_between(cells, i))
            && !carries(cells, i)
        {
            cells.remove(i);
        } else {
            i += 1;
        }
    }
    drop_crumbs(cells, fuzz);
}

/// Cells that are `crumb`s go, but for those by which others hang on the rest and those that others
/// lie on. (Gone from between two, they left a gap of 10 um; what lay over it hung by its end, and
/// fell with the next shaving there: 78 mm3, a pit 4.5 mm deep.)
pub(super) fn drop_idle(cells: &mut Vec<ConvexCell>, crumb: impl Fn(&ConvexCell) -> bool) {
    for i in (0..cells.len()).rev() {
        if cells.len() > 1 && crumb(&cells[i]) && !lies_between(cells, i) && !carries(cells, i) {
            cells.remove(i);
        }
    }
}

/// Whether others lie on both sides of cell `i`, a film: on more of it than its largest face.
fn lies_between(cells: &[ConvexCell], i: usize) -> bool {
    let on = |c: &ConvexCell| super::bonds::shared_face(&cells[i], c).map_or(0.0, |f| f.0);
    let rest = cells.iter().enumerate().filter(|(j, _)| *j != i);
    let widest = (0..cells[i].faces.len()).map(|f| cells[i].face_area(f));
    rest.map(|(_, c)| on(c)).sum::<f64>() > BOTH * widest.fold(0.0, f64::max)
}

/// Whether cells that touch cell `i` hang together by it alone.
fn carries(cells: &[ConvexCell], i: usize) -> bool {
    let touch = |a: usize, b: usize| super::bonds::shared_face(&cells[a], &cells[b]).is_some();
    let on: Vec<usize> = (0..cells.len())
        .filter(|&j| j != i && touch(i, j))
        .collect();
    let Some(&first) = on.first() else {
        return false;
    };
    let (mut group, mut next) = (vec![first], 0);
    while next < group.len() && !on.iter().all(|b| group.contains(b)) {
        for j in 0..cells.len() {
            if j != i && !group.contains(&j) && touch(group[next], j) {
                group.push(j);
            }
        }
        next += 1;
    }
    !on.iter().all(|b| group.contains(b))
}

/// Whether a cell is a film, too thin to stay by itself.
pub(super) fn is_film(cell: &ConvexCell) -> bool {
    thick(cell) < FILM
}

/// Whether a cell is fuzz: too small and thin to stay with nothing hanging on it.
pub(super) fn is_fuzz(cell: &ConvexCell) -> bool {
    cell.volume < SLIVER_VOL && thick(cell) < FUZZ
}

/// How thick a cell is, all over its largest face (m).
pub(super) fn thick(cell: &ConvexCell) -> f64 {
    let widest = (0..cell.faces.len()).map(|f| cell.face_area(f));
    cell.volume / widest.fold(f64::MIN_POSITIVE, f64::max)
}

/// Small cells that hang on nothing but each other are gone.
pub(super) fn drop_loose(cells: &mut Vec<ConvexCell>) {
    drop_crumbs(cells, 0.0);
}

/// Fuzz on which nothing hangs is gone, and small cells that hang on nothing but each other, less
/// than a sliver all together.
fn drop_crumbs(cells: &mut Vec<ConvexCell>, fuzz: f64) {
    let small: Vec<bool> = cells.iter().map(|c| c.volume < SLIVER_VOL).collect();
    if cells.len() <= 1 || !small.contains(&true) {
        return;
    }
    let mut by: Vec<Vec<usize>> = vec![Vec::new(); cells.len()];
    for a in 0..cells.len() {
        for b in (a + 1)..cells.len() {
            let held = super::bonds::shared_face(&cells[a], &cells[b]);
            if held.is_some_and(|(area, ..)| area > EDGE) {
                by[a].push(b);
                by[b].push(a);
            }
        }
    }
    let mut keep = vec![true; cells.len()];
    // (All that hangs together with `from`, without `but`.)
    let together = |from: usize, but: usize, keep: &[bool]| {
        let (mut group, mut next) = (vec![from], 0);
        while next < group.len() {
            for &b in &by[group[next]] {
                if b != but && keep[b] && !group.contains(&b) {
                    group.push(b);
                }
            }
            next += 1;
        }
        group
    };
    for k in 0..cells.len() {
        if !small[k] || thick(&cells[k]) >= fuzz {
            continue;
        }
        let mut on: Vec<usize> = by[k].iter().copied().filter(|b| keep[*b]).collect();
        if let Some(first) = on.pop() {
            let rest = together(first, k, &keep);
            keep[k] = !on.iter().all(|b| rest.contains(b));
        }
    }
    for k in 0..cells.len() {
        if keep[k] && small[k] {
            let group = together(k, k, &keep);
            let all: f64 = group.iter().map(|b| cells[*b].volume).sum();
            if all < SLIVER_VOL {
                group.iter().for_each(|b| keep[*b] = false);
            }
        }
    }
    let mut k = 0;
    cells.retain(|_| {
        k += 1;
        keep[k - 1]
    });
}

#[cfg(test)]
mod tests {
    use super::super::clip::FaceSurface;
    use super::super::shapes::cell_box;
    use super::*;
    use creeer_math::glam::DVec3;

    fn block(lo: [f64; 3], hi: [f64; 3]) -> ConvexCell {
        let (lo, hi) = (DVec3::from(lo), DVec3::from(hi));
        cell_box(0.5 * (lo + hi), 0.5 * (hi - lo), FaceSurface::CutWood).expect("a block")
    }

    /// A crumb beside a tooth's foot that stands a hair over it does not raise the foot when they
    /// are made one: the tooth stays on.
    #[test]
    fn what_hangs_on_a_cell_hangs_on_it_merged() {
        for over in [0.0, 2e-6, 5e-6, 9e-6] {
            let foot = block([-0.16, -0.011, -0.1], [0.0, 0.011, 0.0]);
            let crumb = block([0.0, -0.011, -0.1], [0.0006, 0.011, over]);
            let tooth = block([-0.16, -0.011, 0.0], [-0.004, 0.011, 0.07]);
            let mut cells = vec![foot, crumb, tooth];
            settle_fine(&mut cells, false);
            let tooth = cells.len() - 1;
            assert!(
                (0..tooth)
                    .any(|k| super::super::bonds::shared_face(&cells[k], &cells[tooth]).is_some()),
                "{over} m over it, the tooth came off"
            );
        }
    }
}
