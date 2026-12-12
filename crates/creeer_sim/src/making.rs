//! Making by hand (G1.6d, ADR-0030): a stone's edge worked out from its shape, bark
//! stripped from a branch, and a head bound to a haft. No recipe: each is physics on
//! the pieces as they are. (Brittle stone is chipped through the generic contact
//! path since W3-5 — energy into crack surface at the law's fracture energy, the
//! flake a fifth as thick as long, crumbling where grains are coarser than a tenth
//! of that thickness — what remains here is edge derivation, bark and binding.)
//! No edge is sharper than half a grain: obsidian's are nanometres, chert's microns,
//! granite's a millimetre.
//!
//! **Bark** peels off a fresh branch by hand as a strip of inner bark (bast), its mass the
//! branch's loss. **Binding** sets a head across a haft's end and winds a strip about the joint;
//! what it holds is the strip's strength times its wraps and friction, and a head wedged into
//! the haft's split end the wood's bearing across its grain besides (G2.3, `bind_split`).

use crate::items::{Assembly, Edge, Form, Item, Part, Piece};
use crate::solid::{FaceSurface, SolidBody};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_terrain::geology::rocks::Breaks;
use std::f64::consts::PI;
/// A flake's margin's angle (rad, measured flakes' edges 20–45°) and a core's after flaking (60–80°).
pub const FLAKE_ANGLE: f64 = 30.0 * PI / 180.0;
pub const CORE_ANGLE: f64 = 70.0 * PI / 180.0;
/// No edge is sharper than this (m): an atomic step.
const SHARPEST: f64 = 1e-9;

/// A grainless solid's cutting edge, worked out from its shape (LAWS 7: a
/// thing's edge is a description worked out from its shape and material,
/// for use as a striking head or a binding head — never stored, so it
/// survives exactly as the shape does). `grain_m` is the material's grain
/// size (m) from its law. A worked face (`Flaked` scar) leaves the steep
/// core edge where it came off, unless the grains are coarser than a
/// tenth of that chip's thickness — then the face crumbled and there is
/// no edge, as the crystallites give no margin to hold one. A thin stone
/// (a third as thick as long) carries the keen flake margin. Anything
/// else, and every grained (wood) solid, has no stone edge.
pub fn edge_of(solid: &SolidBody, grain_m: f64) -> Option<Edge> {
    if solid.grain.is_some() {
        return None;
    }
    let radius = (0.5 * grain_m).max(SHARPEST);
    let scar = solid.cells().iter().fold(0.0_f64, |best, cell| {
        cell.faces
            .iter()
            .filter(|f| f.surface == FaceSurface::Flaked)
            .fold(best, |best, f| best.max(face_area(cell, f.ring.as_slice())))
    });
    let (lo, hi) = solid.bounds()?;
    let mut ext = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z];
    ext.sort_by(|a, b| b.total_cmp(a));
    if scar > 0.0 {
        // The scar is the chip's underside, about L × 0.8 L, a fifth as
        // thick as long: recover that chip's thickness from its area.
        let chip = (scar / 0.8).sqrt();
        if grain_m > 0.1 * 0.2 * chip {
            return None;
        }
        let rim = PI * 0.5 * (ext[0] + ext[1]);
        return Some(Edge {
            angle: CORE_ANGLE,
            length: (0.8 * chip).min(rim),
            radius,
        });
    }
    (ext[2] < 0.35 * ext[0]).then_some(Edge {
        angle: FLAKE_ANGLE,
        length: ext[0],
        radius,
    })
}

/// `solid` as a [`Piece`] of the same mass: its bounds lump, scaled so
/// the lump's volume is the solid's, with [`edge_of`]'s edge. The fitted
/// facet itself is not carried (a lump has no facet to carry) — within
/// the stated vis/sim tolerance, the piece swings and binds as the
/// solid it came from.
pub fn piece_of(solid: &SolidBody, grain_m: f64) -> Piece {
    let (lo, hi) = solid.bounds().unwrap_or((DVec3::ZERO, DVec3::splat(0.02)));
    let size = hi - lo;
    let lump = Form::Lump { size }.volume();
    let scale = if lump > 0.0 {
        det::cbrt(solid.volume() / lump)
    } else {
        1.0
    };
    let mut piece = Piece::solid(
        &solid.material,
        solid.density,
        Form::Lump { size: size * scale },
    );
    piece.edge = edge_of(solid, grain_m);
    piece
}

/// Area (m²) of one cell face's polygon (Newell's method, exact for the
/// planar faces the clipper leaves).
fn face_area(cell: &crate::solid::ConvexCell, ring: &[usize]) -> f64 {
    let mut acc = DVec3::ZERO;
    for w in ring.windows(2) {
        acc += cell.vertices[w[0]].cross(cell.vertices[w[1]]);
    }
    if let (Some(&a), Some(&b)) = (ring.first(), ring.last()) {
        acc += cell.vertices[a].cross(cell.vertices[b]);
    }
    0.5 * acc.length()
}
/// Inner bark's thickness on a branch (m), and the least branch radius it peels from (m).
pub const BARK: f64 = 0.0015;
const PEELS_FROM: f64 = 0.006;
/// Bark on bark and wood, wound and pulled tight: friction.
const FRICTION: f64 = 0.5;

/// Gives `flake` (a lump of a rock that breaks) the edge a chipped margin leaves: its
/// length along the flake's long side, as sharp as the rock's grain lets it be. Kept for
/// the creative stone axe (a kit flake made into a tool by hand); brittle work itself
/// goes through the generic contact path, not a piece-shrinking rule.
pub fn flake_edge(flake: &mut Piece, breaks: &Breaks) {
    flake.edge = Some(Edge {
        angle: FLAKE_ANGLE,
        length: flake.form.extents()[0],
        radius: (0.5 * breaks.grain).max(SHARPEST),
    });
}

/// Bark peeled from `branch` (a rod of wood, fresh) as a strip of `bast` (its id and density):
/// the branch thinner by the strip's mass. None if it is no rod or too thin to peel.
pub fn strip(branch: &mut Piece, bast: (&str, f64)) -> Option<Piece> {
    let Form::Rod { radius, length } = branch.form else {
        return None;
    };
    if radius < PEELS_FROM {
        return None;
    }
    let width = 0.5 * 2.0 * PI * radius;
    let strip = Piece::solid(
        bast.0,
        bast.1,
        Form::Block {
            size: DVec3::new(length, width, BARK),
        },
    );
    let lost = strip.mass() / (branch.density * PI * length);
    branch.form = Form::Rod {
        radius: (radius * radius - lost).sqrt(),
        length,
    };
    Some(strip)
}

/// `head` bound across the end of `haft` (a rod) with `binding` (a strip of `strength` Pa along
/// it): an axe or an adze. Its grip is the haft's other end; the head stands out on the side its
/// edge is, a quarter of its length behind.
///
/// # Errors
/// If the haft is no rod, or the binding no strip long enough for two wraps.
pub fn bind(haft: Piece, head: Piece, binding: Piece, strength: f64) -> Result<Assembly, String> {
    bind_split(haft, head, binding, strength, None)
}

/// As [`bind`], the haft's wood `across` its grain this strong (Pa): a head no thicker than the
/// haft goes into its split end, the two halves sprung apart about it and lashed shut (a knapped
/// flake is a fifth as thick as long: thinner than the haft's radius only up to 9 cm, and every
/// blow broke a 10 cm one off its stick, G2.8, the user's play): the split haft of Neolithic
/// axes (the Ötzi axe's forked yew, split-hafted adzes). A blow drives it against the split's
/// two walls, which bear across the grain over the face of the head they hold: the haft's
/// diameter across, its width along the haft. That comes on top of what the lashing holds by
/// friction (it keeps the split closed). A thicker head is only lashed on. (Over the diameter
/// squared, a bigger head held less than its blows load it: a 15 cm flake on a 1 m haft took
/// 6–8 kN a blow into a tree on 7 kN, G2.8, the user's play.)
pub fn bind_split(
    haft: Piece,
    head: Piece,
    binding: Piece,
    strength: f64,
    across: Option<f64>,
) -> Result<Assembly, String> {
    let Form::Rod { radius, length } = haft.form else {
        return Err("a haft is a stick".into());
    };
    let Form::Block { size: strip } = binding.form else {
        return Err("a binding is a strip".into());
    };
    let [long, mid, thin] = head.form.extents();
    // Once about the haft and the head together.
    let wrap = 2.0 * (2.0 * radius + thin) + 2.0 * mid;
    let wraps = (strip.x / wrap).floor();
    if wraps < 2.0 {
        return Err(format!("too short a binding: {wraps} wraps"));
    }
    let tension = strength * strip.y * strip.z;
    let lashed = 2.0 * wraps * tension * FRICTION;
    let diameter = 2.0 * radius;
    let wedged = match across {
        Some(across) if thin < diameter => across * 2.0 * diameter * mid,
        _ => 0.0,
    };
    let hold = lashed + wedged;
    // The head's longest axis across the haft (along y), its edge outward.
    let turn = match head.form {
        Form::Block { size } | Form::Lump { size } if size.y > size.x => DQuat::IDENTITY,
        _ => DQuat::from_rotation_z(PI * 0.5),
    };
    let at = DVec3::new(length - radius, 0.25 * long, 0.0);
    let parts = vec![
        Part {
            piece: haft,
            at: DVec3::X * (0.5 * length),
            turn: DQuat::IDENTITY,
        },
        Part {
            piece: head,
            at,
            turn,
        },
    ];
    Ok(Assembly {
        parts,
        bindings: vec![binding],
        hold,
    })
}

/// The share of a blow's force on `made`'s striking head that its binding bears. What it
/// strikes stops the head; the binding only stops the rest of the tool behind it. The head
/// taken as its mass at the striking point and the rest as its own effective mass there, the
/// binding bears J = F · m_rest / (m_rest + m_head). (Taken as all of F, a 0.8 kg core lashed on
/// a 1.2 m stick came off at its first blow into a tree, G2.8, the user's play.)
pub fn binding_share(made: &Assembly) -> f64 {
    let s = made.swinging();
    let Some(head) = made.parts.get(s.head) else {
        return 1.0;
    };
    let rest = Assembly {
        parts: (made.parts.iter().enumerate())
            .filter(|(k, _)| *k != s.head)
            .map(|(_, p)| p.clone())
            .collect(),
        bindings: Vec::new(),
        hold: 0.0,
    };
    if rest.parts.is_empty() {
        return 1.0;
    }
    let r = rest.swinging();
    let behind = crate::strike::swing_of(r.mass, r.gyration, r.carry, s.strike).mass;
    behind / (behind + head.piece.mass())
}

/// The pieces a made thing falls into when it comes apart.
pub fn apart(made: Assembly) -> Vec<Item> {
    (made.parts.into_iter())
        .map(|p| p.piece)
        .chain(made.bindings)
        .map(|p| Item::Piece(p, Vec::new()))
        .collect()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "making/tests2.rs"]
mod tests2;
