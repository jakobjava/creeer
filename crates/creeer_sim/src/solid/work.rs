//! Unified physical tool-on-solid interaction solver (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! Shared by both the server (authoritative cutting) and the client (live 3D cut-line preview):
//! given any [`SolidBody`], its material properties, the exact raycast [`SolidHit`], the aim and
//! blade orientation in body-local space, and the striking tool's [`ContactProfile`], derives the
//! exact [`SolidCut`] that emerges physically — with zero mode menus and zero tool-name switches.

use super::{FaceSurface, PlaneExtent, SolidBody, SolidCut, SolidHit};
use crate::items::ContactProfile;
use creeer_math::det;
use creeer_math::glam::DVec3;

/// Material strength parameters needed to evaluate tool-on-solid contact work.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkMaterial {
    /// Strength across the grain (Pa) for wood, or uniaxial compressive strength for stone.
    pub across: f64,
    /// Tension/cleavage strength perpendicular to grain (Pa; ~`0.1 * across` for straight-grain wood).
    pub cleave: f64,
    /// Vickers hardness (Pa) of the workpiece.
    pub hardness: f64,
    /// Whether this material is wood (fibrous, peelable bark, grain cleavage).
    pub is_wood: bool,
}

impl WorkMaterial {
    /// Wood material parameters from a tree species' across-grain strength `across` (Pa).
    pub fn wood(across: f64) -> Self {
        Self {
            across: across.max(1e6),
            cleave: (across * 0.08).max(3.5e5),
            hardness: 3.5e7,
            is_wood: true,
        }
    }

    /// Brittle stone material parameters from its Vickers hardness (Pa) and compressive strength (Pa).
    pub fn stone(hardness: f64, strength: f64) -> Self {
        Self {
            across: strength.max(20e6),
            cleave: (strength * 0.15).max(5e6),
            hardness: hardness.max(1e8),
            is_wood: false,
        }
    }
}

/// Striking tool parameters in body-local space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkTool {
    pub profile: ContactProfile,
    /// Vickers hardness of the striking head (Pa).
    pub hardness: f64,
    /// Available kinetic / mechanical work energy for this stroke (J).
    pub energy: f64,
}

/// What kind of physical action emerged from the contact geometry (used for clear HUD & chalk
/// cut-line preview without inventing game modes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkKind {
    /// V-notch chopping across wood grain.
    Notch,
    /// Longitudinal splitting / riving along wood grain (stone axe or wedge -> planks!).
    Cleave,
    /// Clean planar kerf cut (hand saw / bow saw / circular sawblade).
    Saw,
    /// Local bark peeling along a bark face.
    Peel,
    /// Polygonal boring along the tool axis.
    Bore,
    /// Brittle rock flaking / dressing.
    Chip,
}

/// A planned physical cut and its preview geometry in body-local coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkPlan {
    pub kind: WorkKind,
    pub cut: SolidCut,
    /// Two endpoints `(a, b)` in body-local coordinates defining the primary chalk cut-line to
    /// display on the solid surface so the player sees immediately what the stroke will do.
    pub line: (DVec3, DVec3),
    /// Secondary chalk line (e.g. notch mouth or peel circle tangent) for visual clarity.
    pub guide: Option<(DVec3, DVec3)>,
}

/// Wedge friction on wood faces (ADR-0031).
const WEDGE_FRICTION: f64 = 0.30;
/// Calibrated chip volume ratio (ADR-0031: 30 cm spruce felled in ~150 steel axe blows).
const CHIP_K: f64 = 0.26;
/// Bark thickness shaved in a local peel pass (m).
pub const BARK_PEEL_DEPTH: f64 = 0.004;

/// `x` clamped to `[lo, cap]`, where the physical cap wins when it falls
/// below `lo` (a blade shorter than the 60 mm reach floor, a solid
/// smaller than the 250 mm cleave floor): `f64::clamp` panics on an
/// inverted range, and a plan past the cap would invent work (C2).
fn clamp_capped(x: f64, lo: f64, cap: f64) -> f64 {
    if cap < lo { cap } else { x.clamp(lo, cap) }
}

/// Computes the exact [`WorkPlan`] that emerges from driving `tool` into `solid` at `hit`,
/// travelling along `aim_dir` with blade edge oriented along `edge_dir` (all body-local).
///
/// Returns `Err(reason)` if the tool cannot physically cut/chip the material (e.g. blunt stick on
/// wood, soft wood on flint).
pub fn plan_cut(
    solid: &SolidBody,
    mat: WorkMaterial,
    hit: SolidHit,
    aim_dir: DVec3,
    edge_dir: DVec3,
    tool: WorkTool,
) -> Result<WorkPlan, &'static str> {
    let aim = aim_dir.normalize_or_zero();
    // Drive the tool along its actual swing/aim direction (falling back to -hit.normal) so
    // repeated blows into a V-notch deepen straight inward instead of deflecting off the roof!
    let into = if aim != DVec3::ZERO {
        aim
    } else {
        (-hit.normal).normalize_or_zero()
    };
    if into == DVec3::ZERO {
        return Err("invalid hit normal");
    }
    // Project edge_dir perpendicular to `into`.
    let edge = (edge_dir - into * edge_dir.dot(into))
        .normalize_or_zero()
        .max_or_any(into.any_orthonormal_vector());
    let across_edge = into.cross(edge).normalize();

    // 1. Rotary auger: bores a hole along -hit.normal in wood or soft stone.
    if let ContactProfile::Auger { radius, .. } = tool.profile {
        if !mat.is_wood && tool.hardness < 0.75 * mat.hardness {
            return Err("too hard for this bit");
        }
        let area = std::f64::consts::PI * radius * radius;
        let depth = (tool.energy / (area * mat.across * 0.5)).clamp(0.015, 0.25);
        let p = hit.point;
        return Ok(WorkPlan {
            kind: WorkKind::Bore,
            cut: SolidCut::Bore {
                point: p,
                axis: into,
                radius,
                depth,
                sides: 16,
                surface: if mat.is_wood {
                    FaceSurface::CutWood
                } else {
                    FaceSurface::Natural
                },
            },
            line: (p - edge * radius, p + edge * radius),
            guide: Some((p - across_edge * radius, p + across_edge * radius)),
        });
    }

    // 2. Non-wood brittle rock / stone: requires hard striker (`tool.hardness >= 0.25 * mat.hardness`:
    // stone/antler/metal hammerstones knap chert; soft wooden sticks cannot).
    if !mat.is_wood {
        if tool.hardness < 0.25 * mat.hardness {
            return Err("too soft to chip this stone");
        }
        let plane_n = (into + across_edge * 0.55).normalize();
        let depth = (creeer_math::det::cbrt(tool.energy / mat.across) * 0.6).clamp(0.01, 0.08);
        let p = hit.point + into * (depth * 0.4);
        let span = (depth * 1.4).clamp(0.025, 0.14);
        return Ok(WorkPlan {
            kind: WorkKind::Chip,
            cut: SolidCut::Plane {
                point: p,
                normal: plane_n,
                kerf: 0.001,
                extent: Some(PlaneExtent {
                    center: p,
                    along: edge,
                    half_along: span,
                    across: plane_n.cross(edge),
                    half_across: span,
                }),
                surface: FaceSurface::Natural,
            },
            line: (hit.point - edge * span, hit.point + edge * span),
            guide: None,
        });
    }

    // 3. Toothed sawblade on wood: clean planar kerf cut!
    if let ContactProfile::Toothed { kerf, length, .. } = tool.profile {
        // Saw plane contains `into` and `edge`; its normal is `across_edge`.
        let normal = across_edge;
        let bounds = solid.bounds().map_or(0.3, |(lo, hi)| (hi - lo).length());
        // Work per unit kerf area: kerf * across * 0.35.
        let kerf_area = tool.energy / (kerf * mat.across * 0.35).max(1.0);
        let reach = clamp_capped(kerf_area.sqrt() * 0.85, 0.06, length.min(bounds + 0.05));
        let half_line = (length * 0.45).min(bounds * 0.55).max(0.08);
        // The kerf patch is reach deep along `into` and blade-length wide
        // along `edge`. It covers the solid only by actually covering it —
        // never an infinite plane switched on by a diagonal threshold (M1).
        let extent = PlaneExtent {
            center: hit.point + into * (reach * 0.5),
            along: into,
            half_along: reach * 0.5,
            across: edge,
            half_across: half_line,
        };
        return Ok(WorkPlan {
            kind: WorkKind::Saw,
            cut: SolidCut::Plane {
                point: hit.point,
                normal,
                kerf,
                extent: Some(extent),
                surface: FaceSurface::CutWood,
            },
            line: (hit.point - edge * half_line, hit.point + edge * half_line),
            guide: Some((hit.point, hit.point + into * reach.min(0.25))),
        });
    }

    // 4. Continuous cutting wedge (axe, adze, chisel, knapped flint flake) on wood.
    let ContactProfile::Wedge(wedge) = tool.profile else {
        return Err("it only bruised the bark: nothing sharp");
    };
    // Sharpness attenuation: dull blades cut poorly (fixes edge.radius being ignored!).
    let sharpness = 1.0 / (1.0 + wedge.radius / 0.0015);
    let vol_budget = CHIP_K * tool.energy * sharpness
        / (mat.across * (det::tan(0.5 * wedge.angle) + WEDGE_FRICTION));
    if vol_budget <= 1e-7 {
        return Err("too weak or dull to bite into the wood");
    }

    // Check alignment of the blade edge (or strike direction) with the wood's grain direction!
    if let Some(grain) = solid.grain {
        let grain_align = edge.dot(grain).abs();
        let end_grain_strike = aim.dot(grain).abs() > 0.75 && hit.normal.dot(grain).abs() > 0.75;
        // Cleave / rive along the grain if blade aligns with fiber axis (or driving down into end-grain)!
        if grain_align > 0.72 || end_grain_strike {
            // Cleave plane contains the grain axis and `into`.
            let cleave_normal = grain
                .cross(into)
                .normalize_or_zero()
                .max_or_any(across_edge);
            let bounds_span = solid.bounds().map_or(0.5, |(lo, hi)| (hi - lo).length());
            // Real wood Mode-I cleavage fracture energy along grain: G_Ic ≈ 250–550 J/m²
            // (Smith, Landis & Gong 2003). Once initiated by a wedge, a straight-grain split
            // runs the length of a log or board cleanly (riving / firewood splitting).
            let g_ic = (mat.cleave * 0.0009).max(180.0);
            let cleave_area = (tool.energy * sharpness * 0.45) / g_ic;
            let reach = clamp_capped(cleave_area / 0.22, 0.25, bounds_span + 0.15);
            // The crack patch runs `reach` along the grain centred on the
            // wedge and `reach` deep along `into` from it. It splits the
            // solid whole only by covering it — never by switching to an
            // infinite plane at 22% of the bounding diagonal (M1).
            let along = (grain - cleave_normal * grain.dot(cleave_normal))
                .normalize_or_zero()
                .max_or_any(
                    (edge - cleave_normal * edge.dot(cleave_normal))
                        .normalize_or_zero()
                        .max_or_any(across_edge),
                );
            let extent = PlaneExtent {
                center: hit.point + into * (reach * 0.5),
                along,
                half_along: reach * 0.5,
                across: cleave_normal.cross(along),
                half_across: reach * 0.5,
            };
            let line_dir = (grain - hit.normal * grain.dot(hit.normal))
                .normalize_or_zero()
                .max_or_any(edge);
            let half_line = (bounds_span * 0.45).clamp(0.10, 0.65);
            return Ok(WorkPlan {
                kind: WorkKind::Cleave,
                cut: SolidCut::Plane {
                    point: hit.point,
                    normal: cleave_normal,
                    kerf: 0.0012,
                    extent: Some(extent),
                    surface: FaceSurface::CutWood,
                },
                line: (
                    hit.point - line_dir * half_line,
                    hit.point + line_dir * half_line,
                ),
                guide: Some((hit.point, hit.point + into * 0.12)),
            });
        }
    }

    // Grazing angle against bark (`|aim · normal| < 0.42`): peels bark locally!
    if hit.surface == FaceSurface::Bark && aim.dot(hit.normal).abs() < 0.42 {
        let radius = (wedge.length * 1.6).clamp(0.10, 0.28);
        return Ok(WorkPlan {
            kind: WorkKind::Peel,
            cut: SolidCut::Peel {
                point: hit.point,
                radius,
                depth: BARK_PEEL_DEPTH,
            },
            line: (
                hit.point - edge * radius * 0.7,
                hit.point + edge * radius * 0.7,
            ),
            guide: Some((
                hit.point - across_edge * radius * 0.45,
                hit.point + across_edge * radius * 0.45,
            )),
        });
    }

    // Default wedge across wood grain: crisp 45° V-shaped axe notch (ADR-0031) right at `hit.point`!
    let half_angle = (0.5 * wedge.angle)
        .clamp(0.30, 0.55)
        .max(0.5 * std::f64::consts::FRAC_PI_4);
    let half_width = (wedge.length * 2.5).clamp(0.16, 0.40);
    // Use the solid's actual chord width along `edge` for energy -> depth so narrow saplings
    // aren't penalized for empty air outside the trunk, while keeping `half_width` wide enough.
    let solid_span = solid.bounds().map_or(2.0 * half_width, |(lo, hi)| {
        let ext = hi - lo;
        ext.x * edge.x.abs() + ext.y * edge.y.abs() + ext.z * edge.z.abs()
    });
    // A V-notch entering a curved trunk or timber edge has mean chord width ~0.45 of the full span
    // (matches ADR-0031 `chop::depth_of` cylindrical cap integral to within ~5%).
    let cut_width = clamp_capped(solid_span * 0.45, wedge.length * 0.5, 2.0 * half_width);
    // V-wedge volume V = cut_width * depth^2 * tan(half_angle) => solve depth!
    let denom = cut_width * det::tan(half_angle);
    let depth = (vol_budget / denom.max(1e-6)).sqrt().clamp(0.018, 0.14);
    let line_half = half_width.min(0.18);
    let mouth_half = (depth * det::tan(half_angle)).clamp(0.012, 0.09);
    Ok(WorkPlan {
        kind: WorkKind::Notch,
        cut: SolidCut::Wedge {
            point: hit.point,
            into,
            edge,
            depth,
            half_angle,
            half_width,
            surface: FaceSurface::CutWood,
        },
        line: (hit.point - edge * line_half, hit.point + edge * line_half),
        guide: Some((
            hit.point - across_edge * mouth_half,
            hit.point + across_edge * mouth_half,
        )),
    })
}

trait VecFallback {
    fn max_or_any(self, fallback: DVec3) -> DVec3;
}

impl VecFallback for DVec3 {
    fn max_or_any(self, fallback: DVec3) -> DVec3 {
        if self.length_squared() > 1e-12 {
            self
        } else {
            fallback
        }
    }
}
