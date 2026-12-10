//! Unified physical tool-on-solid interaction solver (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! Shared by both the server (authoritative cutting) and the client (live 3D cut-line preview):
//! given any [`SolidBody`], its material properties, the exact raycast [`SolidHit`], the aim and
//! blade orientation in body-local space, and the striking tool's [`ContactProfile`], derives the
//! exact [`SolidCut`] that emerges physically — with zero mode menus and zero tool-name switches.

use super::{FaceSurface, SolidBody, SolidCut, SolidHit};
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

mod calibration;
use calibration::*;

#[cfg(test)]
#[path = "work_tests.rs"]
mod tests;

/// Bark thickness shaved in a local peel pass (m).
pub const BARK_PEEL_DEPTH: f64 = 0.004;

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
        // Boring depth from `BORE_U_FACTOR`'s specific energy (J/m³).
        let depth = (tool.energy / (area * mat.across * BORE_U_FACTOR).max(1.0)).clamp(0.005, 0.25);
        let p = hit.point;
        return Ok(WorkPlan {
            kind: WorkKind::Bore,
            cut: SolidCut::Bore {
                point: p,
                axis: into,
                radius,
                depth,
                sides: 8,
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
        // E ≈ CHIP_VOLUME_FACTOR × σ_c × p³ (σ_c = mat.across, Pa).
        let depth =
            det::cbrt(tool.energy.max(0.0) / (mat.across * CHIP_VOLUME_FACTOR)).clamp(0.01, 0.08);
        let p = hit.point + into * (depth * 0.4);
        let span = (depth * 1.4).clamp(0.025, 0.14);
        return Ok(WorkPlan {
            kind: WorkKind::Chip,
            cut: SolidCut::Plane {
                point: p,
                normal: plane_n,
                kerf: 0.001,
                extent: Some((p, span)),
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
        // Kerf volume a stroke removes: V = E / u_saw, with u_saw scaled
        // from spruce by the species' `across` ratio (oak ≈2.6× spruce),
        // and cheaper when ripping along the grain (research §5).
        let mut u_saw = SAW_U_REF * (mat.across / SPRUCE_ACROSS_REF).max(0.1);
        if solid.grain.is_some_and(|g| into.dot(g).abs() > 0.7) {
            u_saw *= SAW_RIP_FACTOR;
        }
        let kerf_area = (tool.energy.max(0.0) / u_saw) / kerf.max(1e-6);
        // Characteristic side (m) of the kerf-plane patch this stroke cuts.
        let reach = kerf_area.sqrt().clamp(0.004, length.min(bounds + 0.05));
        let full_through = reach >= bounds * 0.45;
        let extent = if full_through {
            None
        } else {
            Some((hit.point + into * (reach * 0.5), reach))
        };
        let half_line = (length * 0.45).min(bounds * 0.55).max(0.08);
        return Ok(WorkPlan {
            kind: WorkKind::Saw,
            cut: SolidCut::Plane {
                point: hit.point,
                normal,
                kerf,
                extent,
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
    if tool.energy.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return Err("too weak to bite into the wood");
    }
    // Dullness raises severing resistance as √edge-radius (calibration.rs).
    let m_r = edge_multiplier(wedge.radius);
    // Useful energy on a fresh surface is its normal component, E·cos²θ
    // (θ from the surface normal); inside an existing notch the wedge faces
    // are guided by the notch walls, so the blow's full energy drives in.
    let normal_cos = (-into.dot(hit.normal)).clamp(0.0, 1.0);
    let fresh = hit.surface != FaceSurface::CutWood;
    let energy_useful = if fresh {
        tool.energy * normal_cos * normal_cos
    } else {
        tool.energy
    };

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
            // Mode-I fracture energy along the grain (J/m²), scaled from
            // green spruce by the species' `across` ratio. Once initiated
            // by a wedge, a straight-grain split runs on (riving): the
            // crack area this blow's fracture share can create is
            // A = FRACTURE_SHARE·E/G_Ic, and its reach along the grain is
            // A divided by the split's width across the solid (m).
            let g_ic = CRACK_ENERGY_REF * (mat.across / SPRUCE_ACROSS_REF).max(0.1);
            let cleave_area = energy_useful * FRACTURE_SHARE / g_ic;
            // The crack's other dimension is along `into` (perpendicular to
            // the grain): its width across the solid (m).
            let width_dir = (into - grain * into.dot(grain))
                .normalize_or_zero()
                .max_or_any(cleave_normal);
            let (grain_span, split_width) = solid.bounds().map_or((0.5, 0.22), |(lo, hi)| {
                let ext = hi - lo;
                (
                    ext.x * grain.x.abs() + ext.y * grain.y.abs() + ext.z * grain.z.abs(),
                    ext.x * width_dir.x.abs()
                        + ext.y * width_dir.y.abs()
                        + ext.z * width_dir.z.abs(),
                )
            });
            let reach = (cleave_area / split_width.max(0.02)).clamp(0.10, grain_span + 0.15);
            let splits_whole = reach >= grain_span * 0.9;
            let extent = if splits_whole {
                None
            } else {
                Some((hit.point + into * (reach * 0.5), reach))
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
                    extent,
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

    // Glance-off on a fresh surface: without bite, the blade skates when
    // tanθ > μ + bite/m_r (θ from the normal). Inside a notch the walls
    // guide the wedge, so no check applies there.
    if fresh {
        let mu_eff = WEDGE_FRICTION + BITE_ACROSS / m_r;
        let crit_cos = 1.0 / (1.0 + mu_eff * mu_eff).sqrt();
        if normal_cos < crit_cos {
            return Err("glanced off the surface: too shallow an angle to bite");
        }
    }

    // Default wedge across wood grain: crisp 45° V-shaped axe notch (ADR-0031) right at `hit.point`!
    let half_angle = (0.5 * wedge.angle)
        .clamp(0.30, 0.55)
        .max(0.5 * std::f64::consts::FRAC_PI_4);
    let half_width = (wedge.length * 2.5).clamp(0.16, 0.40);
    // Engaged edge length (m): the edge where the solid reaches, capped by
    // the solid's actual span along `edge` so narrow saplings are not
    // penalised for empty air outside the trunk.
    let solid_span = solid.bounds().map_or(2.0 * half_width, |(lo, hi)| {
        let ext = hi - lo;
        ext.x * edge.x.abs() + ext.y * edge.y.abs() + ext.z * edge.z.abs()
    });
    let engaged = wedge.length.min(solid_span).max(0.005);
    // Penetration from the wedge-driving integral (research §7): driving
    // the wedge to depth p against mean severing pressure σ̄ on both faces
    // takes W(p) = σ̄·m_r·L_eng·(tan(θ/2) + μ)·p²; equate to the transferred
    // share of the blow's useful energy and solve for p (m).
    let sigma_bar = mat.across * SEVER_PRESSURE_RATIO;
    let tan_half = det::tan((0.5 * wedge.angle).clamp(0.02, 1.20));
    let denom = sigma_bar * m_r * engaged * (tan_half + WEDGE_FRICTION);
    let depth = (BLOW_TRANSFER * energy_useful / denom.max(1e-9))
        .sqrt()
        .clamp(0.0015, 0.20);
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
