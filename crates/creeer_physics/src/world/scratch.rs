//! Scratch buffers for the narrowphase pair loop: polygons, rings and orders reused across
//! pairs instead of a heap `Vec` per candidate face per pair (the pair loop built them for
//! every face of every candidate, and a many-faced hull paid them per pair).
//!
//! The buffers are per thread (the pair loop runs in parallel over items), cleared before
//! every fill and read only within it, so a reused buffer never carries a stale value: the
//! arithmetic is the same `Vec` code as before, only its storage is reused.

use creeer_math::glam::DVec3;

/// One edge's quantities, taken once per hull per pair (`hull_sat::edge_query`).
pub(super) type EdgeBits = (DVec3, DVec3, DVec3, DVec3, DVec3, f64);

pub(super) struct Scratch {
    /// A hull face's corners in the world (`Placed::ring_into`).
    pub ring: Vec<DVec3>,
    /// Ping-pong clip buffers: the polygon clipped by one side plane fills the other.
    pub poly0: Vec<DVec3>,
    pub poly1: Vec<DVec3>,
    /// A polygon's corners in a face's coordinates (`Domain::part`'s points).
    pub points: Vec<[f64; 2]>,
    /// The incident hull's faces ordered by opposition (`hull_sat::pressing`).
    pub order: Vec<usize>,
    /// The faces that reach the reference face (`hull_sat::pressing`).
    pub found: Vec<crate::world::hull_sat::Pressing>,
    /// Both hulls' edges' quantities (`hull_sat::edge_query`).
    pub edges: [Vec<EdgeBits>; 2],
    /// A polygon clipped by one side plane (`clip_by_into`'s output).
    pub clipped: Vec<DVec3>,
}

impl Scratch {
    fn new() -> Self {
        Self {
            ring: Vec::new(),
            poly0: Vec::new(),
            poly1: Vec::new(),
            points: Vec::new(),
            order: Vec::new(),
            found: Vec::new(),
            edges: [Vec::new(), Vec::new()],
            clipped: Vec::new(),
        }
    }
}

std::thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> = std::cell::RefCell::new(Scratch::new());
    /// Differential tests force fresh buffers per call to compare against the reused ones.
    static FRESH: std::cell::Cell<bool> = std::cell::Cell::new(false);
}

/// Whether the narrowphase allocates fresh buffers per call (the old behaviour), for tests
/// that compare the reused buffers against it.
pub(super) fn set_fresh(fresh: bool) {
    FRESH.with(|f| f.set(fresh));
}

/// The thread's scratch buffers, reused across the pairs one thread tests. Already inside a
/// scratch context (a public wrapper reached from an inner path) a call falls back to fresh
/// buffers: the reuse is the outer call's, the values are the same either way.
pub(super) fn with<T>(f: impl FnOnce(&mut Scratch) -> T) -> T {
    if FRESH.with(|f| f.get()) {
        let mut fresh = Scratch::new();
        f(&mut fresh)
    } else {
        if SCRATCH.with(|s| s.try_borrow_mut().is_err()) {
            let mut fresh = Scratch::new();
            f(&mut fresh)
        } else {
            SCRATCH.with(|s| {
                let mut b = s.borrow_mut();
                f(&mut b)
            })
        }
    }
}
