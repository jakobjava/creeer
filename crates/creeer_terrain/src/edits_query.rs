//! Queries over the edit log (`edits.rs`): replacement history, spatial candidates,
//! the edits a grid resolves, point samples. Split out for the 400-line limit.

use crate::edits::{Edit, Edits, FINEST_CELL, INDEX_MARGIN, index_cell, round};
use creeer_math::glam::{DVec3, IVec3};

impl Edits {
    /// Replacements made so far (the sequence [`Self::replaced_since`] takes).
    pub fn replacement_seq(&self) -> u64 {
        self.replacements
    }

    /// The edits among the first `told`, replaced in their place after sequence `seq`, in
    /// log order (each once, however often replaced since). Answered from the retained
    /// journal tail when it reaches back to `seq` — an up-to-date asker (the per-tick
    /// client update) costs O(replacements since), not O(told) (audit M5c) — and by a
    /// scan of the per-edit stamps when the journal was evicted past `seq`.
    pub fn replaced_since(&self, seq: u64, told: usize) -> Vec<usize> {
        if seq >= self.replacements {
            return Vec::new();
        }
        if let Some(&(first, _)) = self.journal.first()
            && first <= seq.saturating_add(1)
        {
            let start = self.journal.partition_point(|&(s, _)| s <= seq);
            let mut out: Vec<usize> = self.journal[start..]
                .iter()
                .map(|&(_, k)| k as usize)
                .filter(|&k| k < told)
                .collect();
            out.sort_unstable();
            out.dedup();
            return out;
        }
        self.replaced_at
            .iter()
            .take(told)
            .enumerate()
            .filter(|&(_, &at)| at > seq)
            .map(|(k, _)| k)
            .collect()
    }

    /// Ids (in log order) of edits that may overlap `lo..hi` widened by `reach` (m), from
    /// the spatial index's cells over that box plus the wide list. Complete: an
    /// overlapping edit is indexed at its nearest brush point's cell, in the widened box.
    /// The query takes whichever complete strategy the box and log make cheapest —
    /// enumerate the box's cells, walk the occupied cells, or every id (audit M5b: a
    /// coarse chunk over a mature log allocated the whole-log list per call, ~6 times a
    /// build; builds now share one memoised window, and the walk stays off the log when
    /// the index occupies fewer cells than the log has edits).
    pub(crate) fn candidates(&self, lo: DVec3, hi: DVec3, reach: f64) -> Vec<u32> {
        let (qlo, qhi) = (lo - reach - INDEX_MARGIN, hi + reach + INDEX_MARGIN);
        let (clo, chi) = (index_cell(qlo), index_cell(qhi));
        let span = |a: i32, b: i32| (i64::from(b) - i64::from(a) + 1) as f64;
        let cells = span(clo.x, chi.x) * span(clo.y, chi.y) * span(clo.z, chi.z);
        let all_ids = || {
            (0..self.log.len())
                .map(|i| u32::try_from(i).expect("fewer than 4 billion edits"))
                .collect::<Vec<u32>>()
        };
        if !cells.is_finite() {
            return all_ids();
        }
        if cells <= self.index.len() as f64 && cells <= (self.log.len() as f64).max(256.0) {
            let mut ids: Vec<u32> = self.wide.clone();
            ids.extend(
                (clo.z..=chi.z)
                    .flat_map(|z| {
                        (clo.y..=chi.y)
                            .flat_map(move |y| (clo.x..=chi.x).map(move |x| IVec3::new(x, y, z)))
                    })
                    .filter_map(|c| self.index.get(&c))
                    .flatten()
                    .copied(),
            );
            ids.sort_unstable();
            ids.dedup();
            return ids;
        }
        if self.index.len() < self.log.len() {
            let mut ids: Vec<u32> = self.wide.clone();
            ids.extend(
                self.index
                    .iter()
                    .filter(|&(&c, _)| c.cmpge(clo).all() && c.cmple(chi).all())
                    .flat_map(|(_, list)| list.iter().copied()),
            );
            ids.sort_unstable();
            ids.dedup();
            return ids;
        }
        all_ids()
    }

    /// The edits whose brush, widened by its round, overlaps the box `lo..hi` and that a grid
    /// of `cell` metres can resolve (radius at least half a cell), in order, from the index.
    pub fn affecting(&self, lo: DVec3, hi: DVec3, cell: f64) -> Vec<Edit> {
        let reach = round(cell);
        self.candidates(lo, hi, reach)
            .into_iter()
            .map(|i| &self.log[i as usize])
            .filter(|e| {
                let (blo, bhi) = e.brush().bounds();
                e.brush().radius() >= 0.5 * cell
                    && (blo - reach).cmple(hi).all()
                    && (bhi + reach).cmpge(lo).all()
            })
            .copied()
            .collect()
    }

    /// Whether any fill after edit `k` overlaps `lo..hi` (a hole's `last_near`).
    pub fn any_fill_after(&self, k: usize, lo: DVec3, hi: DVec3) -> bool {
        self.candidates(lo, hi, 0.0).into_iter().any(|i| {
            let e = &self.log[i as usize];
            let (blo, bhi) = e.brush().bounds();
            (i as usize) > k
                && matches!(e, Edit::Fill(..))
                && blo.cmple(hi).all()
                && bhi.cmpge(lo).all()
        })
    }

    /// The edits whose brush may contain `p`, in log order (cell edits merged with wide).
    pub fn near(&self, p: DVec3) -> impl Iterator<Item = &Edit> {
        let log: &[Edit] = &self.log;
        let in_cell: &[u32] = self.index.get(&index_cell(p)).map_or(&[], Vec::as_slice);
        let mut cell = in_cell
            .iter()
            .copied()
            .map(move |i| (i, &log[i as usize]))
            .peekable();
        let mut wide = self
            .wide
            .iter()
            .copied()
            .map(move |i| (i, &log[i as usize]))
            .peekable();
        std::iter::from_fn(move || {
            let next = match (cell.peek(), wide.peek()) {
                (Some(&(i, _)), Some(&(j, _))) if j < i => wide.next(),
                (Some(_), _) => cell.next(),
                _ => wide.next(),
            };
            next.map(|(_, e)| e)
        })
    }

    /// Applies every edit at `p` to a generated density, with the finest grid's rounds.
    pub fn density(&self, p: DVec3, generated: f64) -> f64 {
        let round = round(FINEST_CELL);
        self.near(p).fold(generated, |d, e| e.apply(p, d, round))
    }

    /// The rock of the last fill among `edits` whose brush contains `p` (within `tolerance`),
    /// unless a later dig took that place; `None` means the generator's rock.
    pub fn material(edits: &[Edit], p: DVec3, tolerance: f64) -> Option<u16> {
        edits.iter().rev().find_map(|e| {
            (e.brush().distance(p) <= tolerance).then_some(match e {
                Edit::Fill(_, rock) => Some(*rock),
                Edit::Dig(_) => None,
            })
        })?
    }
}
