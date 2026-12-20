//! Allocate per-group contact storage before walking the detected pairs.
use super::{Body, Contact, Found, Geometry, Measure, Patch, Shape};

pub(super) struct Parts {
    pub list: Vec<Contact>,
    pub patches: Vec<Patch>,
    pub faces: Vec<Geometry>,
    pub measures: Vec<Measure>,
    pub shapes: Vec<Shape>,
    pub rigid: bool,
}

pub(super) fn allocate(
    groups: &[Vec<usize>],
    bodies: &[Body],
    group_of: &[usize],
    found: &[Found],
) -> Vec<Parts> {
    let mut counts = vec![0; groups.len()];
    for (a, ..) in found {
        counts[group_of[*a]] += 1;
    }
    groups
        .iter()
        .zip(counts)
        .map(|(group, n)| {
            // Match stepping::step. Even one deformable body requires full patch operators.
            let rigid = group
                .iter()
                .all(|&b| bodies[b].structure.element_count() == 0);
            Parts {
                list: Vec::with_capacity(n),
                patches: Vec::new(),
                faces: Vec::with_capacity(if rigid { n / 4 } else { 0 }),
                measures: Vec::with_capacity(n),
                shapes: Vec::new(),
                rigid,
            }
        })
        .collect()
}
