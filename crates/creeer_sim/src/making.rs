//! Making by hand (G1.6d, ADR-0030): what a blow breaks off a stone, bark stripped from a branch,
//! and a head bound to a haft. No recipe: each is physics on the pieces as they are, so the same
//! blow knaps chert to a sharp edge and crumbles granite.
//!
//! **A blow breaks a brittle piece** (a rock with `Breaks`). A share of the blow's energy goes
//! into new crack surface at the rock's fracture energy G_c; the flake is as long as that surface
//! allows (two faces of about L × 0.8 L), a fifth as thick. Where the rock's grains are coarser
//! than a tenth of the flake's thickness, the flake crumbles to grit; else it comes off whole,
//! its margin a feather edge, and the core keeps a steeper edge where it came from. No edge is
//! sharper than half a grain: obsidian's are nanometres, chert's microns, granite's a millimetre.
//!
//! **Bark** peels off a fresh branch by hand as a strip of inner bark (bast), its mass the
//! branch's loss. **Binding** sets a head across a haft's end and winds a strip about the joint;
//! what it holds is the strip's strength times its wraps and friction, and a head wedged into
//! the haft's split end the wood's bearing across its grain besides (G2.3, `bind_split`).

use crate::items::{Assembly, Bulk, Edge, Form, Item, Part, Piece};
use crate::solid::{FaceSurface, SolidBody};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_terrain::geology::rocks::Breaks;
use std::f64::consts::PI;

/// The share of a blow's energy that goes into new crack surface. Calibrated: a 20 J
/// hard-hammer blow on chert takes off a flake about 4 cm long, as experimental knapping's
/// hard-hammer flakes are; the rest goes into motion, heat and sound.
pub const INTO_CRACKS: f64 = 0.005;
/// The smallest flake that comes off (m): a blow too weak for it only bruises.
pub const SMALLEST_FLAKE: f64 = 0.005;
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

/// What a blow broke off.
#[derive(Clone, Debug, PartialEq)]
pub enum Broken {
    /// A flake, with its edge.
    Flake(Piece),
    /// Grit: the rock crumbled.
    Grit(Bulk),
}

/// A blow of `energy` (J) on brittle `piece` (a rock that `breaks`): what comes off, if anything;
/// the piece shrinks by it and keeps an edge where it came from.
pub fn knap(piece: &mut Piece, breaks: &Breaks, energy: f64) -> Option<Broken> {
    let area = INTO_CRACKS * energy / breaks.fracture_energy;
    let long = piece.form.extents()[0];
    let length = (area / 1.6).sqrt().min(0.6 * long);
    if length < SMALLEST_FLAKE {
        return None;
    }
    let size = DVec3::new(length, 0.8 * length, 0.2 * length);
    let mut volume = Form::Lump { size }.volume();
    // At most a third of what is left at a blow.
    volume = volume.min(piece.form.volume() / 3.0);
    let scale = det::cbrt((piece.form.volume() - volume) / piece.form.volume());
    let mass = piece.density * volume;
    piece.form = scaled(piece.form, scale);
    let size = size * det::cbrt(volume / Form::Lump { size }.volume());
    let radius = (0.5 * breaks.grain).max(SHARPEST);
    let crumbles = breaks.grain > 0.1 * size.z;
    if !crumbles {
        let rim = PI * 0.5 * (piece.form.extents()[0] + piece.form.extents()[1]);
        let had = piece.edge.map_or(0.0, |e| e.length);
        piece.edge = Some(Edge {
            angle: CORE_ANGLE,
            length: (had + size.y).min(rim),
            radius,
        });
    }
    Some(if crumbles {
        Broken::Grit(Bulk {
            mass,
            composition: vec![(piece.material.clone(), 1.0)],
            temperature: 288.15,
            specific_heat: 800.0,
            grain: breaks.grain,
            // Loose grit packs to about 60 % solid.
            bulk_density: 0.6 * piece.density,
        })
    } else {
        let mut flake = Piece::solid(&piece.material, piece.density, Form::Lump { size });
        flake.edge = Some(Edge {
            angle: FLAKE_ANGLE,
            length: size.x,
            radius,
        });
        Broken::Flake(flake)
    })
}

fn scaled(form: Form, s: f64) -> Form {
    match form {
        Form::Block { size } => Form::Block { size: size * s },
        Form::Lump { size } => Form::Lump { size: size * s },
        Form::Ball { radius } => Form::Ball { radius: radius * s },
        Form::Rod { radius, length } => Form::Rod {
            radius: radius * s,
            length: length * s,
        },
    }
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
