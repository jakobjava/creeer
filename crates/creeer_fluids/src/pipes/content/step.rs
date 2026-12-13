//! A tracer's step: parts draw off pipes' downstream ends, settle nodes upstream
//! first, then feed pipes' upstream ends with their node's content.

use super::{Holding, PARTS, Tracer, same};
use creeer_network::Sum;
use std::collections::VecDeque;

/// The step's scratch: inflows, settle order, and the deferred/pass-through buffers.
#[derive(Clone, Debug, Default)]
pub(super) struct Scratch {
    inflow: Vec<f64>,
    order: Vec<usize>,
    starts: Vec<usize>,
    passing: Vec<usize>,
    waiting: Vec<usize>,
    out: Vec<f64>,
    fill: Vec<usize>,
    sums: Vec<Sum>,
    /// Flushed pipes' pass-through (mass, then quantities, per line), credited downstream.
    pending: Vec<f64>,
    pend_to: Vec<usize>,
    /// What each holdup line's parcels gave this part (kg).
    taken: Vec<f64>,
    /// Cyclic transfers deferred a part (per node: mass, then quantities).
    deferred: Vec<f64>,
    settled: Vec<bool>,
    /// Fluid a node may still forward this part (a Mix: at most what reached it).
    avail: Vec<f64>,
}

impl Tracer {
    /// Carries its content by `flows` for `dt` seconds, `draws` taken off at each node;
    /// returns the parts taken. Loops of links holding nothing are a part behind.
    pub fn step(&mut self, flows: &[f64], draws: &[f64], dt: f64) -> usize {
        let n = self.k + 1;
        let flush = (self.lines.iter().zip(flows))
            .filter(|(l, _)| l.holdup > 0.0)
            .map(|(l, m)| m.abs() * dt / l.holdup)
            .fold(0.0f64, f64::max);
        // At most half a pipe's fluid leaves it in a part (so it leaves before any enters).
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let parts = ((2.0 * flush).ceil() as usize).clamp(1, PARTS);
        #[allow(clippy::cast_precision_loss)]
        let tau = dt / parts as f64;
        self.settle_order(flows, draws);
        let mut s = std::mem::take(&mut self.scratch);
        let mut sums = std::mem::take(&mut s.sums);
        sums.clear();
        sums.resize(2 * n, Sum::default());
        let (imported, exported) = sums.split_at_mut(n);
        resize_to(&mut s.inflow, self.points.len() * n, 0.0);
        resize_to(&mut s.pending, self.lines.len() * n, 0.0);
        resize_to(&mut s.pend_to, self.lines.len(), 0);
        resize_to(&mut s.taken, self.lines.len(), 0.0);
        resize_to(&mut s.deferred, self.points.len() * n, 0.0);
        resize_to(&mut s.settled, self.points.len(), false);
        resize_to(&mut s.avail, self.points.len(), 0.0);
        let mut deferred_any = false;
        for _ in 0..parts {
            s.inflow.fill(0.0);
            s.settled.iter_mut().for_each(|x| *x = false);
            // Last part's deferred cyclic transfers and flushed pipes' pass-through
            // arrive at their nodes now.
            if deferred_any {
                for i in 0..self.points.len() {
                    let from = s.deferred[i * n..(i + 1) * n].to_vec();
                    add_into(&mut s.inflow[i * n..(i + 1) * n], &from);
                }
                s.deferred.fill(0.0);
                deferred_any = false;
            }
            for l in 0..self.lines.len() {
                if s.pending[l * n] > 0.0 {
                    let to = s.pend_to[l];
                    let from = s.pending[l * n..(l + 1) * n].to_vec();
                    add_into(&mut s.inflow[to * n..(to + 1) * n], &from);
                    s.pending[l * n..(l + 1) * n].fill(0.0);
                }
            }
            for (l, (line, &m)) in self.lines.iter_mut().zip(flows).enumerate() {
                s.taken[l] = 0.0;
                if line.holdup > 0.0 && m != 0.0 {
                    let to = if m > 0.0 { line.b } else { line.a };
                    s.taken[l] = draw(
                        &mut line.parcels,
                        m.abs() * tau,
                        m > 0.0,
                        &mut s.inflow[to * n..(to + 1) * n],
                    );
                }
            }
            for &i in &s.order {
                s.settled[i] = true;
                let p = &mut self.points[i];
                let inflow = &s.inflow[i * n..(i + 1) * n];
                // A Mix holds nothing: it forwards at most what reached it this part.
                let mut avail = if p.holding == Holding::Mix {
                    inflow[0]
                } else {
                    f64::INFINITY
                };
                match p.holding {
                    Holding::Source => {
                        (exported.iter_mut().zip(inflow)).for_each(|(e, x)| e.add(*x))
                    }
                    Holding::Mix => {
                        if inflow[0] > 0.0 {
                            p.content
                                .iter_mut()
                                .zip(&inflow[1..])
                                .for_each(|(c, x)| *c = x / inflow[0]);
                        }
                    }
                    Holding::Store => {
                        let mass = p.mass + inflow[0];
                        if mass > 0.0 {
                            let was = p.mass;
                            p.content
                                .iter_mut()
                                .zip(&inflow[1..])
                                .for_each(|(c, x)| *c = (was * *c + x) / mass);
                        }
                        p.mass = mass - s.out[i] * tau;
                    }
                }
                if p.holding != Holding::Source && draws[i] > 0.0 {
                    let m = (draws[i] * tau).min(avail);
                    avail -= m;
                    exported[0].add(m);
                    (exported[1..].iter_mut().zip(&p.content)).for_each(|(e, c)| e.add(m * c));
                }
                // On through links holding nothing; to an already-settled node
                // (a loop) the transfer is deferred a part.
                for &l in &s.passing[s.starts[i]..s.starts[i + 1]] {
                    let line = &self.lines[l];
                    let m = (flows[l].abs() * tau).min(avail);
                    avail -= m;
                    let to = if flows[l] > 0.0 { line.b } else { line.a };
                    let into = if s.settled[to] {
                        deferred_any = true;
                        &mut s.deferred[to * n..(to + 1) * n]
                    } else {
                        &mut s.inflow[to * n..(to + 1) * n]
                    };
                    add_scaled(into, m, &p.content);
                }
                s.avail[i] = avail;
            }
            for (l, (line, &m)) in self.lines.iter_mut().zip(flows).enumerate() {
                let from = if m > 0.0 { line.a } else { line.b };
                let p = &self.points[from];
                if line.holdup > 0.0 && m != 0.0 {
                    // The parcels' shortfall passes through (pending downstream);
                    // a Mix feeds at most what it has left to forward.
                    let d = m.abs() * tau;
                    let shortfall = (d - s.taken[l]).max(0.0);
                    let retained = (d - shortfall).min(s.avail[from]);
                    s.avail[from] -= retained;
                    if retained > 0.0 {
                        feed(&mut line.parcels, retained, m > 0.0, &p.content);
                    }
                    if shortfall > 0.0 {
                        add_scaled(&mut s.pending[l * n..(l + 1) * n], shortfall, &p.content);
                        s.pend_to[l] = if m > 0.0 { line.b } else { line.a };
                    }
                }
                if p.holding == Holding::Source && m != 0.0 {
                    let m = m.abs() * tau;
                    imported[0].add(m);
                    (imported[1..].iter_mut().zip(&p.content)).for_each(|(e, c)| e.add(m * c));
                }
            }
            // A Mix's unforwarded rest waits for the next part (deferred credit).
            for i in 0..self.points.len() {
                let rest = s.avail[i];
                if self.points[i].holding == Holding::Mix && rest > 0.0 && rest.is_finite() {
                    let slot = &mut s.deferred[i * n..(i + 1) * n];
                    add_scaled(slot, rest, &self.points[i].content);
                    deferred_any = true;
                    s.avail[i] = 0.0;
                }
            }
        }
        // Extra settle for the last part's late arrivals: Sources export, Stores
        // absorb, a Mix forwards its slug in proportion to its outflows' last
        // amounts (re-passing while forwards land upstream, nodes+1 at most).
        s.inflow.fill(0.0);
        for l in 0..self.lines.len() {
            if s.pending[l * n] > 0.0 {
                let to = s.pend_to[l];
                let from = s.pending[l * n..(l + 1) * n].to_vec();
                add_into(&mut s.inflow[to * n..(to + 1) * n], &from);
            }
        }
        for i in 0..self.points.len() {
            let from = s.deferred[i * n..(i + 1) * n].to_vec();
            add_into(&mut s.inflow[i * n..(i + 1) * n], &from);
        }
        let mut passes = 0;
        loop {
            let mut any = false;
            for (i, &demand) in draws.iter().enumerate().take(self.points.len()) {
                if s.inflow[i * n] <= 0.0 {
                    continue;
                }
                any = true;
                let (mass, rest) = (s.inflow[i * n], s.inflow[i * n + 1..(i + 1) * n].to_vec());
                s.inflow[i * n..(i + 1) * n].fill(0.0);
                match self.points[i].holding {
                    Holding::Source => book_out(exported, mass, &rest),
                    Holding::Store => {
                        let p = &mut self.points[i];
                        let total = p.mass + mass;
                        if total > 0.0 {
                            let was = p.mass;
                            p.content
                                .iter_mut()
                                .zip(&rest)
                                .for_each(|(c, x)| *c = (was * *c + x) / total);
                        }
                        p.mass = total;
                    }
                    Holding::Mix => {
                        let ratio: Vec<f64> = rest.iter().map(|x| x / mass).collect();
                        self.points[i].content.copy_from_slice(&ratio);
                        // kind: 0 draw, 1 passing link, 2 feed (its line index)
                        let mut wants: Vec<(u8, usize, f64)> = Vec::new();
                        if demand > 0.0 {
                            wants.push((0, 0, demand * tau));
                        }
                        wants.extend(
                            s.passing[s.starts[i]..s.starts[i + 1]]
                                .iter()
                                .map(|&l| (1, l, flows[l].abs() * tau)),
                        );
                        wants.extend(self.lines.iter().enumerate().filter_map(|(l, line)| {
                            let from = if flows[l] > 0.0 { line.a } else { line.b };
                            (line.holdup > 0.0 && flows[l] != 0.0 && from == i && s.taken[l] > 0.0)
                                .then_some((2, l, s.taken[l]))
                        }));
                        let total: f64 = wants.iter().map(|w| w.2).sum();
                        if total <= 0.0 || passes > self.points.len() {
                            book_out(exported, mass, &rest);
                            continue;
                        }
                        let mut used = 0.0;
                        let per = mass / total;
                        for (k, &(kind, l, want)) in wants.iter().enumerate() {
                            let share = if k + 1 == wants.len() {
                                mass - used
                            } else {
                                want * per
                            };
                            used += share;
                            if kind == 0 {
                                exported[0].add(share);
                                (exported[1..].iter_mut().zip(&ratio))
                                    .for_each(|(e, c)| e.add(share * c));
                            } else if kind == 1 {
                                let (a, b) = (self.lines[l].a, self.lines[l].b);
                                let to = if flows[l] > 0.0 { b } else { a };
                                add_scaled(&mut s.inflow[to * n..(to + 1) * n], share, &ratio);
                            } else {
                                feed(&mut self.lines[l].parcels, share, flows[l] > 0.0, &ratio);
                            }
                        }
                    }
                }
            }
            passes += 1;
            if !any {
                break;
            }
        }
        for q in 0..n {
            self.ledgers[q].import(imported[q].value());
            self.ledgers[q].export(exported[q].value());
        }
        s.sums = sums;
        self.scratch = s;
        parts
    }
    /// The nodes in an order that settles every link holding nothing's upstream node before
    /// its downstream one (Kahn's), and what leaves each node (kg/s).
    fn settle_order(&mut self, flows: &[f64], draws: &[f64]) {
        let s = &mut self.scratch;
        let count = self.points.len();
        s.out.clear();
        s.out.extend_from_slice(&draws[..count]);
        s.starts.clear();
        s.starts.resize(count + 1, 0);
        s.waiting.clear();
        s.waiting.resize(count, 0);
        let passes = |l: &super::Line, m: f64| l.holdup <= 0.0 && m != 0.0;
        for (l, &m) in self.lines.iter().zip(flows) {
            let (from, to) = if m > 0.0 { (l.a, l.b) } else { (l.b, l.a) };
            s.out[from] += m.abs();
            if passes(l, m) {
                s.starts[from + 1] += 1;
                s.waiting[to] += 1;
            }
        }
        (1..=count).for_each(|i| s.starts[i] += s.starts[i - 1]);
        s.passing.clear();
        s.passing.resize(s.starts[count], 0);
        s.fill.clear();
        s.fill.extend_from_slice(&s.starts[..count]);
        for (j, (l, &m)) in self.lines.iter().zip(flows).enumerate() {
            if passes(l, m) {
                let from = if m > 0.0 { l.a } else { l.b };
                s.passing[s.fill[from]] = j;
                s.fill[from] += 1;
            }
        }
        s.order.clear();
        s.order.extend((0..count).filter(|&i| s.waiting[i] == 0));
        let mut next = 0;
        while next < s.order.len() {
            let i = s.order[next];
            next += 1;
            for &l in &s.passing[s.starts[i]..s.starts[i + 1]] {
                let (a, b) = (self.lines[l].a, self.lines[l].b);
                let to = if flows[l] > 0.0 { b } else { a };
                s.waiting[to] -= 1;
                if s.waiting[to] == 0 {
                    s.order.push(to);
                }
            }
        }
        // Loop nodes never free: they settle last, in index order (deferred a part).
        if s.order.len() < count {
            s.order.extend((0..count).filter(|&i| s.waiting[i] > 0));
        }
    }
}
/// Draws `mass` off a pipe's parcels at its second end (`back`) or first, into `into`;
/// returns what they gave (less than `mass` only when they ran out).
fn draw(parcels: &mut VecDeque<f64>, mut mass: f64, back: bool, into: &mut [f64]) -> f64 {
    let want = mass;
    let n = into.len();
    while mass > 0.0 && !parcels.is_empty() {
        let at = if back { parcels.len() - n } else { 0 };
        let have = parcels[at];
        let take = have.min(mass);
        into[0] += take;
        for q in 1..n {
            into[q] += take * parcels[at + q];
        }
        mass -= take;
        if take >= have {
            if back {
                parcels.truncate(at);
            } else {
                parcels.drain(..n);
            }
        } else {
            parcels[at] = have - take;
        }
    }
    want - mass
}
/// Adds `from` (mass, then quantities) into `into`, elementwise.
fn add_into(into: &mut [f64], from: &[f64]) {
    into.iter_mut().zip(from).for_each(|(x, y)| *x += *y);
}
/// Empties `v` to `len` copies of `val` (a step buffer's start).
fn resize_to<T: Clone>(v: &mut Vec<T>, len: usize, val: T) {
    v.clear();
    v.resize(len, val);
}
/// Adds `scale` kg of `content` into a (mass, quantities) slot.
fn add_scaled(into: &mut [f64], scale: f64, content: &[f64]) {
    into[0] += scale;
    (into[1..].iter_mut().zip(content)).for_each(|(x, c)| *x += scale * c);
}
/// Books `mass` and its quantity amounts out (a source's takings, a stranded slug).
fn book_out(exported: &mut [Sum], mass: f64, amounts: &[f64]) {
    exported[0].add(mass);
    (exported[1..].iter_mut().zip(amounts)).for_each(|(e, x)| e.add(*x));
}
/// Feeds `mass` of `content` into a pipe at its first end (`front`) or second.
fn feed(parcels: &mut VecDeque<f64>, mass: f64, front: bool, content: &[f64]) {
    let n = content.len() + 1;
    if !parcels.is_empty() {
        let at = if front { 0 } else { parcels.len() - n };
        let end = parcels.range(at + 1..at + n);
        if end.zip(content).all(|(a, b)| same(*a, *b)) {
            parcels[at] += mass;
            return;
        }
    }
    if front {
        content.iter().rev().for_each(|&c| parcels.push_front(c));
        parcels.push_front(mass);
    } else {
        parcels.push_back(mass);
        parcels.extend(content);
    }
}
