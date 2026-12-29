//! What a push or a blow breaks off (ADR-0154): a thin piece that stands out bends like any beam,
//! and lets go where it is weakest. From the place struck, sections are tried through what stands
//! there, all along it either way; each lets go at the force that brings its
//! stress to the wood's strength across it, along the grain at a fraction of what it bears across,
//! if the blow brings that force and the energy for the crack (both are needed: Leguillon 2002).
//!
//! Nothing here knows of a gap, a tooth or a tool: a sliver, a corner and a thin tooth of short
//! grain break by the same rule, and what is thick does not.

use super::snap_section::{TOUCH, area, run, section};
use crate::solid::bonds::BondEnd;
use crate::solid::clip::{ConvexCell, SplitHalf, split_fine};
use crate::solid::section::CrossSection;
use crate::solid::{FaceSurface, PlaneExtent, SolidBody, SolidCut};
use creeer_materials::MatterLaw;
use creeer_math::det;
use creeer_math::glam::{DMat3, DVec2, DVec3};
use std::cmp::Ordering;

/// A piece is felt across in so many ways through the place struck, leant so far from square to the
/// push (rad), to find how it goes on: the so many ways across which it is thinnest, halved in on so
/// often.
const WAYS: u32 = 12;
const LEANT: [f64; 5] = [-0.7, -0.35, 0.0, 0.35, 0.7];
const AXES: usize = 3;
const FINER: u32 = 4;
/// How far along it is tried where it lets go (m: the first, each so many times the last, and how
/// many), and the weakest few again a little before and behind (shares).
const FIRST: f64 = 1.5e-3;
const TIMES: f64 = 1.3;
const PLACES: usize = 18;
const CLOSER: usize = 3;
const NEAR: [f64; 6] = [0.89, 0.93, 0.97, 1.04, 1.08, 1.13];
/// So many are tried for whether the crack does part them.
const CHECKED: usize = 6;
/// Wood is stronger across its grain the less of it is stressed: the tables' strength is that of
/// this volume (m3), and rises with this power (Eurocode 5, 3.3 and 6.1.3: `k_vol`).
const OF_VOLUME: f64 = 0.01;
const LESS_IS_STRONGER: f64 = 0.2;
/// What the crack itself takes (m), and how far past the section it is drawn.
const CRACK: f64 = 0.1e-3;
const PAST: f64 = 0.4e-3;
/// A tool's side bears on so wide a strip (m): an edge a few millimetres thick, and what the wood
/// gives under it.
const PRESSED: f64 = 4e-3;
/// What went as chips is what was to come off, so nearly (a share of it).
const CHIPS: f64 = 0.3;
/// A round section's shear is so many times its mean (a rectangle's).
const SHEAR: f64 = 1.5;

/// Where a piece would break off, and what that takes.
#[derive(Clone, Debug)]
pub struct Snap {
    pub cut: SolidCut,
    /// The force where it is pushed (N), and the energy it must bring (J).
    pub force: f64,
    pub energy: f64,
    /// How much comes off (m3).
    pub volume: f64,
    /// The crack's outline (the solid's frame), a closed ring for each cell it goes through.
    pub rim: Vec<Vec<DVec3>>,
}

/// Which cells hang together, and where they touch.
type Joined = [(usize, usize, DVec3)];

fn joined(solid: &SolidBody) -> Vec<(usize, usize, DVec3)> {
    let bonds = solid.bonds_with_law(None).into_iter();
    (bonds.filter(|b| b.damage < 1.0))
        .filter_map(|b| match (b.a, b.b) {
            (BondEnd::Cell(x), BondEnd::Cell(y)) => Some((x.into(), y.into(), b.centroid)),
            _ => None,
        })
        .collect()
}

/// One section tried: what it takes, the cells it goes through, and which way and how far out.
struct Tried {
    force: f64,
    energy: f64,
    s: CrossSection,
    own: Vec<usize>,
    out: DVec3,
    far: f64,
}

impl Tried {
    /// How much comes off (m3): the side `hit` is on, if it parts that from the rest and it is the
    /// lighter. What is pushed comes off, and only that bears on the section. (A corner beside the
    /// place pushed is as weak, but nothing pulls at it.)
    fn parts(&self, cells: &[ConvexCell], joined: &Joined, hit: DVec3) -> Option<f64> {
        let away = |p: DVec3| (p - self.s.origin).dot(self.s.normal);
        let beyond = self.s.normal * -away(hit).signum();
        let mut sides = [0.0, 0.0];
        for k in &self.own {
            let cell = &cells[*k];
            let cut = split_fine(cell, beyond, beyond.dot(self.s.origin), FaceSurface::Split);
            let of = |half: &SplitHalf| match half {
                SplitHalf::Cell(c) => c.volume,
                _ => 0.0,
            };
            sides[0] += of(&cut.0);
            sides[1] += of(&cut.1);
        }
        let mut open: Vec<(usize, usize)> = (joined.iter())
            .filter_map(|(a, b, at)| {
                let side = usize::from((*at - self.s.origin).dot(beyond) > 0.0);
                match (self.own.contains(a), self.own.contains(b)) {
                    (true, false) => Some((*b, side)),
                    (false, true) => Some((*a, side)),
                    _ => None,
                }
            })
            .collect();
        let mut on = vec![None; cells.len()];
        while let Some((k, side)) = open.pop() {
            match on[k] {
                Some(was) if was != side => return None,
                Some(_) => continue,
                None => on[k] = Some(side),
            }
            sides[side] += cells[k].volume;
            open.extend(joined.iter().filter_map(|(a, b, _)| {
                let next = match k {
                    _ if k == *a => *b,
                    _ if k == *b => *a,
                    _ => return None,
                };
                (!self.own.contains(&next)).then_some((next, side))
            }));
        }
        (sides[0] < sides[1]).then_some(sides[0])
    }
}

/// What a section takes to let go, pushed along `way` at `hit`: the force and the energy.
fn takes(
    s: &CrossSection,
    (hit, way): (DVec3, DVec3),
    law: &MatterLaw,
    grain: Option<DVec3>,
) -> Option<(f64, f64)> {
    let n = s.normal;
    let middle = s.origin + s.u * s.centroid.x + s.v * s.centroid.y;
    let moment = (hit - middle).cross(way);
    let (mu, mv) = (moment.dot(s.u), moment.dot(s.v));
    let whole = s.i_uu * s.i_vv - s.i_uv * s.i_uv;
    if whole <= 0.0 {
        return None;
    }
    // (Per newton: what holds the piece gives back the push and its moment.)
    let a = (mv * s.i_uu + mu * s.i_uv) / whole;
    let b = (-mu * s.i_vv - mv * s.i_uv) / whole;
    let at = |p: &DVec2| (*p - s.centroid).dot(DVec2::new(a, b)) - way.dot(n) / s.area;
    let pulled = s.vertices.iter().map(at).fold(0.0, f64::max);
    let sheared = SHEAR * way.reject_from(n).length() / s.area;

    let along = grain.map_or(1.0, |g| n.dot(g).abs().min(1.0));
    let angle = det::acos(along);
    let across = grain.map_or(1.0, |_| {
        let stressed = s.area * det::pow(s.area, 0.5);
        det::pow((OF_VOLUME / stressed).max(1.0), LESS_IS_STRONGER)
    });
    let strength = MatterLaw::hankinson(
        law.f_m_par,
        (law.f_t_perp * across).min(law.f_m_par),
        law.hankinson_n[2],
        angle,
    );
    // (Fibres are sheared apart along them, not through.)
    let slips = grain.map_or(1.0, |_| 1.0 - along * along);
    let force = 1.0 / (pulled / strength).max(slips * sheared / law.f_v);
    if !force.is_finite() {
        return None;
    }

    let lever = (hit - middle).dot(n).abs();
    let bends = DVec2::new(mu, mv);
    let stiff = bends.normalize_or_zero();
    let second =
        s.i_uu * stiff.x * stiff.x + s.i_vv * stiff.y * stiff.y - 2.0 * s.i_uv * stiff.x * stiff.y;
    let e = law.e_par.map_or(f64::INFINITY, |par| {
        MatterLaw::hankinson(par, law.e_perp.unwrap_or(par), 2.0, angle)
    });
    let bent = force * force * bends.length_squared() * lever / (6.0 * e * second.max(1e-18));
    let crack = law.g_split + (law.g_cross - law.g_split) * along * along;
    Some((force, bent.max(crack * s.area)))
}

/// The ways a piece goes on from `middle`: those across which it is thinnest, each less than its
/// neighbours, the thinnest first.
fn axes(cells: &[ConvexCell], middle: DVec3, way: DVec3) -> Vec<DVec3> {
    let (side, other) = way.any_orthonormal_pair();
    let axis = |k: u32, lean: usize| {
        let (s, c) = det::sin_cos(std::f64::consts::PI * f64::from(k) / f64::from(WAYS));
        let (up, level) = det::sin_cos(LEANT[lean]);
        (side * c + other * s) * level + way * up
    };
    let area = |n: DVec3| area(cells, middle, n).unwrap_or(f64::INFINITY);
    let areas: Vec<[f64; 5]> = (0..WAYS)
        .map(|k| std::array::from_fn(|l| area(axis(k, l))))
        .collect();
    let mut least: Vec<(f64, DVec3)> = Vec::new();
    for k in 0..WAYS {
        for l in 0..LEANT.len() {
            let here = areas[k as usize][l];
            // (Half a turn round, an axis is itself again, leant the other way.)
            let beside = |by: u32| {
                let on = (k + by) % WAYS;
                let turned = k + by >= WAYS && by == 1 || by > 1 && k == 0;
                areas[on as usize][if turned { LEANT.len() - 1 - l } else { l }]
            };
            let less = beside(1).min(beside(WAYS - 1));
            let leant = (l > 0).then(|| areas[k as usize][l - 1]);
            let more = areas[k as usize].get(l + 1).copied();
            let least_of = leant.into_iter().chain(more).fold(less, f64::min);
            if here.is_finite() && here <= least_of {
                least.push((here, axis(k, l)));
            }
        }
    }
    least.sort_by(|a, b| a.0.total_cmp(&b.0));
    least.truncate(AXES);
    // (Then to a few degrees.)
    for (small, n) in &mut least {
        let mut by = 0.5 * std::f64::consts::PI / f64::from(WAYS);
        for _ in 0..FINER {
            let (u, v) = n.any_orthonormal_pair();
            for way in [u, -u, v, -v] {
                let leant = (*n + way * by).normalize();
                let a = area(leant);
                if a < *small {
                    (*small, *n) = (a, leant);
                }
            }
            by *= 0.5;
        }
    }
    least.into_iter().map(|(_, n)| n).collect()
}

/// Which of two sections is the better one, each with what comes off with it.
type Better<'a> = dyn Fn(&(Tried, f64), &(Tried, f64)) -> Ordering + 'a;

/// Sections tried through what stands where it is pushed, each with what comes off with it (m3).
/// `best` first are looked at closer.
fn tried(
    solid: &SolidBody,
    law: &MatterLaw,
    (hit, way): (DVec3, DVec3),
    best: &Better<'_>,
) -> Vec<(Tried, f64)> {
    let cells = solid.cells();
    let grain = solid.grain.and_then(DVec3::try_normalize);
    let deep = run(&cells, hit + way * TOUCH, way);
    if deep <= 0.0 {
        return Vec::new();
    }
    let middle = hit + way * (0.5 * deep);
    let joined = joined(solid);
    let at = &|out: DVec3, far: f64| {
        let (s, own) = section(&cells, middle + out * far, out)?;
        let (force, energy) = takes(&s, (hit, way), law, grain)?;
        let t = Tried {
            force,
            energy,
            s,
            own,
            out,
            far,
        };
        let off = t.parts(&cells, &joined, hit)?;
        Some((t, off))
    };
    // (Across a slant it is taken for as weak as wood pulled at that slant: only where across its
    // thinnest nothing comes off, in a rim say, is it tried across another.)
    let along = axes(&cells, middle, way).into_iter().map(|n| {
        let along = [n, -n].into_iter().flat_map(|out| {
            let reach = run(&cells, middle, out);
            let places = std::iter::successors(Some(FIRST), |far| Some(far * TIMES));
            let within = places.take(PLACES).take_while(move |far| *far < reach);
            within.filter_map(move |far| at(out, far))
        });
        along.collect::<Vec<_>>()
    });
    let mut found = (along.into_iter().find(|f| !f.is_empty())).unwrap_or_default();
    found.sort_by(best);
    let closer: Vec<_> = (found.iter().take(CLOSER))
        .flat_map(|(t, _)| NEAR.map(|k| (t.out, t.far * k)))
        .filter_map(|(out, far)| at(out, far))
        .collect();
    found.extend(closer);
    found.sort_by(best);
    found
}

/// The first of these that a crack does part from `solid`.
fn first(solid: &SolidBody, found: impl Iterator<Item = (Tried, f64)>) -> Option<Snap> {
    let pieces = solid.components_with_law(None).len();
    found.take(CHECKED).find_map(|(t, off)| {
        let (cut, s) = (crack(&t.s), &t.s);
        let mut broken = solid.clone();
        let gone = broken.apply(cut.clone()).removed_volume;
        // (So small a bit is none to handle: it is gone with the crack, as chips.)
        let parted = broken.components_with_law(None).len() == pieces + 1;
        let at = |p: &DVec2| s.origin + s.u * p.x + s.v * p.y;
        let rim = s.polygons.iter().map(|ring| ring.iter().map(at).collect());
        (parted || (gone / off - 1.0).abs() < CHIPS).then(|| Snap {
            cut,
            force: t.force,
            energy: t.energy,
            volume: off,
            rim: rim.collect(),
        })
    })
}

/// Where what stands at `hit` lets go first when it is pushed along `way` (both the solid's frame),
/// if anything stands there that would come off.
pub fn weakest(solid: &SolidBody, law: &MatterLaw, hit: DVec3, way: DVec3) -> Option<Snap> {
    let least = |a: &(Tried, f64), b: &(Tried, f64)| a.0.force.total_cmp(&b.0.force);
    let found = tried(solid, law, (hit, way.try_normalize()?), &least);
    first(solid, found.into_iter())
}

/// What a hand's push of `force` (N) at `hit` along `way`, or a blow that brings `energy` (J) and
/// bears on as much as the wood does (`bears`, N), breaks off: all it can. (The fine tip of a spike
/// goes at a touch; pushed on, the tool meets the next of it, and so on down.)
pub fn breaks(
    solid: &SolidBody,
    law: &MatterLaw,
    (hit, way): (DVec3, DVec3),
    (force, energy, bears): (f64, f64, f64),
) -> Option<Snap> {
    let goes = |t: &Tried| t.force <= force || (t.energy <= energy && t.force <= bears);
    let most = |a: &(Tried, f64), b: &(Tried, f64)| {
        let first = goes(&b.0).cmp(&goes(&a.0));
        first.then(b.1.total_cmp(&a.1))
    };
    let found = tried(solid, law, (hit, way.try_normalize()?), &most);
    first(solid, found.into_iter().filter(|(t, _)| goes(t)))
}

/// The most the wood bears where the side of a tool, its length `along`, is pressed on it at `hit`
/// (N): then it is crushed there, and the tool goes in instead.
pub fn bears(solid: &SolidBody, law: &MatterLaw, (hit, way): (DVec3, DVec3), along: DVec3) -> f64 {
    let (Some(way), cells) = (way.try_normalize(), solid.cells()) else {
        return 0.0;
    };
    let Some(along) = along.reject_from(way).try_normalize() else {
        return 0.0;
    };
    let inside = hit + way * (10.0 * TOUCH);
    let wide = run(&cells, inside, along) + run(&cells, inside, -along);
    let angle = solid.grain.and_then(DVec3::try_normalize);
    let angle = angle.map_or(0.0, |g| det::acos(way.dot(g).abs().min(1.0)));
    let strength = MatterLaw::hankinson(law.f_c_par, law.f_c_perp, law.hankinson_n[1], angle);
    strength * wide * PRESSED
}

/// The crack across the section, no wider than it is.
fn crack(s: &CrossSection) -> SolidCut {
    // (Turned so that its box is the smallest: beside it stand other parts.)
    let turned = |k: i32| {
        let (sin, cos) = det::sin_cos(std::f64::consts::PI * f64::from(k) / 24.0);
        let (x, y) = (DVec2::new(cos, sin), DVec2::new(-sin, cos));
        let span = |way: DVec2| {
            let far = |p: &DVec2| p.dot(way);
            let lo = s.vertices.iter().map(far).fold(f64::INFINITY, f64::min);
            let hi = s.vertices.iter().map(far).fold(f64::NEG_INFINITY, f64::max);
            (lo, hi)
        };
        let ((x0, x1), (y0, y1)) = (span(x), span(y));
        ((x1 - x0) * (y1 - y0), x, y, (x0, x1), (y0, y1))
    };
    let (_, x, y, (x0, x1), (y0, y1)) = (0..12)
        .map(turned)
        .fold(turned(0), |a, b| if b.0 < a.0 { b } else { a });
    let world = DMat3::from_cols(s.u, s.v, s.normal);
    let own = |p: DVec2| world * p.extend(0.0);
    let centre = s.origin + own(x * (0.5 * (x0 + x1)) + y * (0.5 * (y0 + y1)));
    SolidCut::Kerf {
        point: centre,
        normal: s.normal,
        kerf: CRACK,
        extent: PlaneExtent {
            center: centre,
            along: own(x),
            half_along: 0.5 * (x1 - x0) + PAST,
            across: own(y),
            half_across: 0.5 * (y1 - y0) + PAST,
        },
        surface: FaceSurface::Split,
    }
}
