//! Making by hand (G1.6d, ADR-0030): a stone's edge worked out from its shape, and a
//! head bound to a haft. No recipe: each is physics on the pieces as they are.
//! (Brittle stone is chipped through the generic contact path since W3-5 — energy
//! into crack surface at the law's fracture energy, the flake a fifth as thick as
//! long, crumbling where grains are coarser than a tenth of that thickness. Bark
//! peels through the same generic contact path since GS-14: a tangential graze
//! lifts the bark layer (sizing's `SolidCut::Peel`, depth the law's bark
//! thickness), so no bark function remains here.)
//! No edge is sharper than half a grain: obsidian's are nanometres, chert's microns,
//! granite's a millimetre.
//!
//! **Binding** sets a head across a haft's end and winds a strip about the joint;
//! what it holds is the strip's strength times its wraps and friction, and a head wedged into
//! the haft's split end the wood's bearing across its grain besides (G2.3, `bind_split`).
//! Lengths enter through the pieces' actual extents, never their form kind (GS-14).

use crate::items::{Assembly, Edge, Form, Item, Part, Piece};
use crate::solid::{FaceSurface, SolidBody};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use std::f64::consts::PI;
/// A flake's margin's angle (rad, measured flakes' edges 20–45°) and a core's after flaking (60–80°).
pub const FLAKE_ANGLE: f64 = 30.0 * PI / 180.0;
pub const CORE_ANGLE: f64 = 70.0 * PI / 180.0;
/// No edge is sharper than this (m): an atomic step.
const SHARPEST: f64 = 1e-9;

/// A grainless solid's cutting edge worked out from its shape (LAWS 7:
/// never stored, so it survives exactly as the shape does). A `Flaked`
/// scar leaves the steep core edge unless grains coarser than a tenth
/// of that chip's thickness crumbled it; a thin stone carries the keen
/// flake margin. Grained (wood) solids have no stone edge.
pub fn edge_of(solid: &SolidBody, grain_m: f64) -> Option<Edge> {
    if solid.grain.is_some() {
        return None;
    }
    let radius = (0.5 * grain_m).max(SHARPEST);
    let scar = solid
        .cells()
        .iter()
        .flat_map(|cell| {
            cell.faces
                .iter()
                .enumerate()
                .filter(|(_, f)| f.surface == FaceSurface::Flaked)
                .map(move |(i, _)| cell.face_area(i))
        })
        .fold(0.0_f64, f64::max);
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
    thin_margin(ext, radius)
}

/// The one thin-margin geometry (LAWS 4/7: the face you see is the face that
/// strikes, named by no recipe): ext longest-first (m), `radius` the margin's
/// tip radius (m) as sharp as the material's grain lets it be; anything
/// thicker than a third of its length stays blunt, as its shape says.
fn thin_margin(ext: [f64; 3], radius: f64) -> Option<Edge> {
    (ext[2] < 0.35 * ext[0]).then_some(Edge {
        angle: FLAKE_ANGLE,
        length: ext[0],
        radius,
    })
}

/// A pristine stone piece's knapped margin, from its shape alone — [`edge_of`]'s
/// thin branch, with no scar to steepen it: thin grainless rock carries the keen
/// flake margin along its long side, as sharp as half its grain; anything thicker
/// stays blunt, as its shape says. `grain_m` (m) is the rock's grain from the
/// packs; loose ground and metals are not rocks (`Breaks`) and never reach this.
pub fn stone_margin(form: Form, grain_m: f64) -> Option<Edge> {
    thin_margin(form.extents(), (0.5 * grain_m).max(SHARPEST))
}

/// `solid` as a [`Piece`] of the same mass: its bounds lump scaled so
/// the lump's volume is the solid's (scale 1 for an untouched lump;
/// a few percent otherwise), with [`edge_of`]'s edge.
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
/// One turn of binding about `haft` and `head` together (m of strip): twice
/// across haft-plus-head and twice along the head's middle extent, from the
/// pieces' actual extents (a rod haft's diameter is its middle extent).
pub fn wrap_around(haft: &Piece, head: &Piece) -> f64 {
    let (_, diameter, _) = haft_extents(haft);
    let [_, mid, thin] = head.form.extents();
    2.0 * (diameter + thin) + 2.0 * mid
}

/// A haft's length and diameter (m) from its actual extents, whatever its form:
/// longest extent along it, the next across it.
fn haft_extents(haft: &Piece) -> (f64, f64, f64) {
    let [length, diameter, across] = haft.form.extents();
    (length, diameter, across)
}

/// `head` bound across the end of `haft` with `binding` (a strip of `strength` Pa along
/// it): an axe or an adze. Its grip is the haft's other end; the head stands out on the side its
/// edge is, a quarter of its length behind. Lengths are the pieces' actual extents, whatever
/// their forms (GS-14): a rod haft's diameter is its middle extent, a strip binding's length
/// its longest. `friction` is the Coulomb coefficient (dimensionless) between the binding's
/// material and the haft's, resolved by the caller from the packs (`Densities::friction`):
/// the hold the lashing gets by friction is the strip's tension times its wraps times this
/// pair value, never a constant here.
///
/// # Errors
/// If the haft's extents take no winding, the binding is too short for two wraps, or
/// `friction` is non-finite or negative.
pub fn bind(
    haft: Piece,
    head: Piece,
    binding: Piece,
    strength: f64,
    friction: f64,
) -> Result<Assembly, String> {
    bind_split(haft, head, binding, strength, None, friction)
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
    friction: f64,
) -> Result<Assembly, String> {
    // Boundary guard: a pair value from pack data must be a friction coefficient
    // before it can hold anything. Zero is lawful (no friction hold; a wedged
    // head can still be held by the split walls).
    if !friction.is_finite() || friction < 0.0 {
        return Err(format!(
            "friction {friction} is no friction coefficient: finite and at least 0"
        ));
    }
    let (length, diameter, _) = haft_extents(&haft);
    if !(length > 0.0 && diameter > 0.0 && length.is_finite() && diameter.is_finite()) {
        return Err(format!(
            "a haft {length:.3} m long and {diameter:.3} m across takes no winding"
        ));
    }
    let radius = 0.5 * diameter;
    let [strip_len, strip_wid, strip_thick] = binding.form.extents();
    let [long, mid, thin] = head.form.extents();
    // Once about the haft and the head together.
    let wrap = wrap_around(&haft, &head);
    let wraps = (strip_len / wrap).floor();
    if wraps < 2.0 || !wraps.is_finite() {
        return Err(format!(
            "a strip of {strip_len:.2} m winds {wraps:.0} turns about the {wrap:.2} m joint: \
             two turns ({:.2} m) would hold",
            2.0 * wrap
        ));
    }
    let tension = strength * strip_wid * strip_thick;
    let lashed = 2.0 * wraps * tension * friction;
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

/// Three steel bars bent and forged into one hooked bar (G3.1 phase 2,
/// research §1.5): the `shank` (a rod through the bench's dog hole, its
/// length along the assembly's `+x` from the bend, a stub past the bend the
/// other way), the `jaw` (a rod along `+y` from the bend, over the work)
/// and the `tip` (a short rod along `+x` at the jaw's far end, down onto
/// the work's edge). One piece of bent steel: no binding about it, so what
/// the bend holds is `strength` (Pa, the steel's shear strength from its
/// law) over the shank's section — a forged bend, not a lashing. The caller
/// sizes the bars from their material's density, as [`bind_split`] takes
/// its pieces.
///
/// # Errors
/// If any bar is no rod.
pub fn hook_bar(shank: Piece, jaw: Piece, tip: Piece, strength: f64) -> Result<Assembly, String> {
    let (
        Form::Rod {
            radius: sr,
            length: sl,
        },
        Form::Rod { length: jl, .. },
        Form::Rod { length: tl, .. },
    ) = (shank.form, jaw.form, tip.form)
    else {
        return Err("a hooked bar is bars: shank, jaw and tip are rods".into());
    };
    // The shank passes the bend: most of it below the jaw (through the dog
    // hole), a stub above it to tap. Its centre sits past the bend by a
    // quarter of its length, so the stub is a quarter long.
    let hold = strength * PI * sr * sr;
    Ok(Assembly {
        parts: vec![
            Part {
                piece: shank,
                at: DVec3::new(0.25 * sl, 0.0, 0.0),
                turn: DQuat::IDENTITY,
            },
            Part {
                piece: jaw,
                at: DVec3::new(0.0, 0.5 * jl, 0.0),
                turn: DQuat::from_rotation_z(0.5 * PI),
            },
            Part {
                piece: tip,
                at: DVec3::new(0.5 * tl, jl, 0.0),
                turn: DQuat::IDENTITY,
            },
        ],
        bindings: Vec::new(),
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
