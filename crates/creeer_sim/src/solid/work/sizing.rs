//! Contact-work sizing (ADR-0048 calibration in `super::calibration`): given a
//! solid, its material law, a hit and a [`super::Contact`], the cut that emerges
//! from the contact geometry. No tool is ever asked which it is (LAWS 7): the
//! profile (wedge, teeth, point, auger), the grain, the surface and the angles
//! decide, with numbers from the workpiece's `MatterLaw` and the pair friction
//! the caller resolved into the contact.

use super::VecFallback;
use super::calibration::*;
use super::patch::*;
use crate::items::ContactProfile;
use crate::solid::{FaceSurface, SolidBody, SolidCut, SolidHit};
use creeer_materials::{HotWork, MatterLaw};
use creeer_math::det;
use creeer_math::glam::DVec3;

/// The material response to one [`super::Contact`] (ARCHITECTURE SS2 step 3): the
/// sizing inside `apply_contact`, demoted from the former `plan_cut` (ADR-0048's
/// calibrated integrals, unchanged). Given the solid, its law and the hit, derives
/// the exact cut and what emerged from the contact geometry.
///
/// Returns `Err(reason)` if the tool cannot physically cut/chip the material (e.g. blunt stick on
/// wood, soft wood on flint). Every material number comes from `law` (pack data,
/// LAWS law 2); grain presence on the solid, not a material flag, tells a fibrous
/// body from a grainless one.
pub(super) fn plan(
    solid: &SolidBody,
    law: &MatterLaw,
    hot: Option<&HotWork>,
    hit: SolidHit,
    c: &super::Contact,
) -> Result<SolidCut, &'static str> {
    let aim = c.aim_dir.normalize_or_zero();
    // Drive along the actual swing/aim direction (fallback -hit.normal) so V-notch blows deepen straight, not off the roof.
    let into = if aim != DVec3::ZERO {
        aim
    } else {
        (-hit.normal).normalize_or_zero()
    };
    if into == DVec3::ZERO {
        return Err("invalid hit normal");
    }
    // Project edge_dir perpendicular to `into`.
    let edge = (c.edge_dir - into * c.edge_dir.dot(into))
        .normalize_or_zero()
        .max_or_any(into.any_orthonormal_vector());
    let across_edge = into.cross(edge).normalize();

    // Nothing from nothing (LAWS 3): no energy, no matter moved, any profile.
    if c.energy_j.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return Err("no energy in the strike: nothing moves");
    }

    // 1. Rotary auger: bores a hole along -hit.normal in wood or soft stone.
    if let ContactProfile::Auger { radius, .. } = c.profile {
        if solid.grain.is_none() && c.hardness_pa < 0.75 * law.hardness {
            return Err("too hard for this bit");
        }
        let area = std::f64::consts::PI * radius * radius;
        // Boring depth from the law's specific energy (J/m³); no minimum
        // depth: depth tends to 0 as the energy does.
        let depth = (c.energy_j / (area * law.u_bore).max(1.0)).clamp(0.0, 0.25);
        let p = hit.point;
        return Ok(SolidCut::Bore {
            point: p,
            axis: into,
            radius,
            depth,
            sides: 16,
            // A bore's wall is longitudinal wood: long grain (the Split tag).
            surface: if solid.grain.is_some() {
                FaceSurface::Split
            } else {
                FaceSurface::Natural
            },
        });
    }

    // 2. Hot metal (S7, round-1 B2): a blunt blow above the flow-stress
    // knee dents plastically — dispatched on the caller's resolved hot
    // data + blunt profile + `is_hot` alone, BEFORE the grain block, so
    // no grain/hardness proxy gates it (a grained hot solid dents too).
    // Keyed only on the surface temperature against the hot-flow curve,
    // never on what the solid is called. The dent is the existing
    // plane-slab removal, sized wide and shallow from the hammer face:
    // patch half-side from the tip radius, depth from the transferred
    // work over the flow stress in the plastic zone (zone depth ~ patch
    // half-side, mean strain depth/zone), so removed volume =
    // BLOW_TRANSFER·E/σ_flow. Compaction is applied by the caller
    // (`super::hot::compact`) from the volume this removes. Hardness is
    // judged against the resistance met: hot indentation hardness is
    // ~3x flow stress (Tabor 1951), so the chip ratio reads on 3 sigma.
    if let Some(hot) = hot
        && let ContactProfile::Blunt { tip_radius } = c.profile
        && hot.is_hot(solid.heat.surface_k)
    {
        let sigma = hot.flow_at(solid.heat.surface_k).max(1.0);
        if c.hardness_pa < CHIP_HARDNESS_RATIO * 3.0 * sigma {
            return Err("too soft to dent this metal");
        }
        let normal_cos = (-into.dot(hit.normal)).clamp(0.0, 1.0);
        let e_useful = c.energy_j * normal_cos * normal_cos;
        let ext0 = solid.bounds().map_or(DVec3::splat(0.2), |(lo, hi)| hi - lo);
        let edge_span0 = ext0.x * edge.x.abs() + ext0.y * edge.y.abs() + ext0.z * edge.z.abs();
        let span = (0.45 * tip_radius)
            .min(edge_span0.max(0.0) * 0.5)
            .min(ext0.max_element() * 0.3)
            .max(1e-4);
        let span_into = ext0.x * into.x.abs() + ext0.y * into.y.abs() + ext0.z * into.z.abs();
        let area = 4.0 * span * span;
        let mut depth = BLOW_TRANSFER * e_useful / (4.0 * sigma * span * span).max(1e-9);
        depth = depth.clamp(0.0, span_into.max(0.0));
        let vol0 = solid.volume();
        if area * depth > vol0 / 3.0 && area > 0.0 {
            depth = vol0 / 3.0 / area;
        }
        let p = hit.point + into * (depth * 0.4);
        return Ok(SolidCut::Plane {
            point: p,
            normal: into,
            kerf: depth,
            extent: Some(chip_extent(p, edge, into, span)),
            // A forged dent face, not a flaked scar.
            surface: FaceSurface::Natural,
        });
    }

    // 3. Grainless brittle solid (rock/stone): requires a hard striker
    // (the one hardness gate: `CHIP_HARDNESS_RATIO` vs the workpiece law's hardness — hammerstones chip chert, soft sticks cannot).
    if solid.grain.is_none() {
        if c.hardness_pa < CHIP_HARDNESS_RATIO * law.hardness {
            return Err("too soft to chip this stone");
        }
        // Flake length: crack area A = CRACK_SHARE·E/G_c over two L×0.8L faces gives L = √(A/1.6) (a fifth as thick); capped by the solid (0.6× extent, edge span, swept box ≤⅓ vol).
        let mut flake = (CRACK_SHARE * c.energy_j / law.g_split.max(1.0) / 1.6).sqrt();
        let vol = solid.volume();
        let ext = solid.bounds().map_or(DVec3::splat(0.2), |(lo, hi)| hi - lo);
        let edge_span = ext.x * edge.x.abs() + ext.y * edge.y.abs() + ext.z * edge.z.abs();
        flake = flake.min(0.6 * ext.max_element()).min(edge_span.max(0.0));
        let swept = flake * flake * (0.2 * flake);
        if swept > vol / 3.0 && swept > 0.0 {
            flake *= det::cbrt((vol / 3.0) / swept);
        }
        let thick = 0.2 * flake;
        let plane_n = (into + across_edge * 0.55).normalize();
        let p = hit.point + into * (thick * 0.4);
        let span = CHIP_EXTENT_FACTOR * flake * 0.5;
        return Ok(SolidCut::Plane {
            point: p,
            normal: plane_n,
            kerf: thick,
            extent: Some(chip_extent(p, edge, plane_n, span)),
            // The scar a chip leaves is a flaked (conchoidal) face.
            surface: FaceSurface::Flaked,
        });
    }

    // 4. Toothed sawblade on wood: clean planar kerf cut!
    if let ContactProfile::Toothed {
        kerf,
        pitch,
        length,
        ..
    } = c.profile
    {
        // Saw plane contains `into` and `edge`; its normal is `across_edge`.
        let normal = across_edge;
        let bounds = solid.bounds().map_or(0.3, |(lo, hi)| (hi - lo).length());
        // Kerf volume a stroke removes: V = E / u_saw, u_saw the workpiece law's
        // own gross specific energy from data, cheaper when ripping along the
        // grain by the law's rip factor.
        let mut u_saw = law.u_saw;
        if solid.grain.is_some_and(|g| into.dot(g).abs() > 0.7) {
            u_saw *= law.saw_rip_factor;
        }
        // Tooth pitch (GS-13, research L2): coarser teeth clear more matter per joule; u_saw scales by sqrt(reference pitch / pitch) (calibration header; degenerate pitch plans blind).
        if pitch > 0.0 && pitch.is_finite() {
            u_saw *= (TOOTH_PITCH_REF_M / pitch).sqrt();
        }
        let kerf_area = (c.energy_j / u_saw.max(1.0)) / kerf.max(1e-6);
        // Characteristic side (m) of this stroke's kerf patch; no minimum.
        let reach = kerf_area.sqrt().clamp(0.0, length.min(bounds + 0.05));
        let half_line = (length * 0.45).min(bounds * 0.55).max(0.08);
        // Bounded patch by construction (M1): see `patch::saw_extent`.
        let extent = saw_extent(hit.point, into, edge, reach, half_line);
        return Ok(SolidCut::Plane {
            point: hit.point,
            normal,
            kerf,
            extent: Some(extent),
            surface: FaceSurface::CutWood,
        });
    }

    // 5. Tangential work on bark lifts it (spud push, drawknife pull,
    // grazing edge): the grazing seam `|aim · normal| < 0.42` with a real
    // travel direction, for a wedge edge and a blunt face alike — what
    // travels along the surface pays the cambium shear, whatever profile
    // travels. Depth is the workpiece law's bark thickness (the species'
    // own layer, pack data) scaled by what the tangential work pays
    // toward separating that layer over the patch: fraction =
    // clamp(W_tangential / (bark_separation x pi r^2), 0, 1), W_tangential
    // the tangential share E(1-(aim.normal)^2) of the stroke (the
    // complement of the wedge branch's E cos^2 bite below). A law stating
    // no bark thickness never peels here and the contact falls through to
    // the ordinary rules (a square blunt blow still only bruises at the
    // wedge gate); a directionless contact (zero aim) likewise falls
    // through — with nothing travelling tangentially, nothing shears.
    if aim != DVec3::ZERO
        && hit.surface == FaceSurface::Bark
        && aim.dot(hit.normal).abs() < 0.42
        && let Some(thickness) = law.bark_thickness
        && thickness > 0.0
        && thickness.is_finite()
    {
        // Patch radius from the working face's width (an edge's length, a
        // blunt face's diameter), bounded as the former wedge peel's was.
        let width = match c.profile {
            ContactProfile::Wedge(w) => w.length,
            ContactProfile::Blunt { tip_radius } => 2.0 * tip_radius,
            ContactProfile::Toothed { .. } | ContactProfile::Auger { .. } => 0.0,
        };
        let radius = (width * 1.6).clamp(0.10, 0.28);
        // Fraction of the layer this stroke's tangential work separates
        // (LAWS 3: energy pays for separation; a pat cannot take the
        // whole layer). No stated separation: the pass pays its way.
        let fraction = match law.bark_separation {
            Some(g) if g > 0.0 && g.is_finite() => {
                let cos = aim.dot(hit.normal);
                let w_tangential = c.energy_j * (1.0 - cos * cos).clamp(0.0, 1.0);
                let area = std::f64::consts::PI * radius * radius;
                (w_tangential / (g * area)).clamp(0.0, 1.0)
            }
            _ => 1.0,
        };
        return Ok(SolidCut::Peel {
            point: hit.point,
            radius,
            depth: thickness * fraction,
        });
    }

    // 6. Continuous cutting wedge (axe, adze, chisel, knapped flint flake) on wood.
    let ContactProfile::Wedge(wedge) = c.profile else {
        return Err("it only bruised the bark: nothing sharp");
    };
    // Dullness raises severing resistance as √edge-radius (calibration.rs).
    let m_r = edge_multiplier(wedge.radius);
    // Useful energy: E·cos²θ on fresh surfaces; full E inside a notch,
    // whose walls guide the wedge.
    let normal_cos = (-into.dot(hit.normal)).clamp(0.0, 1.0);
    let fresh = !matches!(hit.surface, FaceSurface::CutWood | FaceSurface::Split);
    let energy_useful = if fresh {
        c.energy_j * normal_cos * normal_cos
    } else {
        c.energy_j
    };
    // Orientation vs grain, continuously (GS-4, ADR-0071 D2c; audit row 34):
    // no threshold flips the outcome at a fixed angle. Bite resistance
    // lerps between its across- and with-grain process fits by
    // (edge·grain)² (endpoints bit-identical to the former branch), wedge
    // crushing resistance is the law's Hankinson compression at the drive
    // angle, and wedge-vs-split is priced below from the same law's numbers.
    let grain_align = solid.grain.map_or(0.0, |g| edge.dot(g).abs());

    // Glance-off on fresh surfaces, every orientation: the blade skates
    // when tanθ > μ + bite/m_r. Inside a notch the walls guide the wedge.
    if fresh {
        let bite = BITE_ACROSS + (BITE_WITH_GRAIN - BITE_ACROSS) * grain_align * grain_align;
        let mu_eff = c.friction + bite / m_r;
        let crit_cos = 1.0 / (1.0 + mu_eff * mu_eff).sqrt();
        if normal_cos < crit_cos {
            return Err("glanced off the surface: too shallow an angle to bite");
        }
    }

    // Wedge candidate, sized first (its depth prices the split against it):
    // crisp 45° V-shaped axe notch (ADR-0031) right at `hit.point`.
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
    // Wedge-driving integral (§7): W(p) = σ̄·m_r·L_eng·(tan(θ/2)+μ)·p²
    // set equal to the transferred share of useful energy; solve for p.
    // σ at the drive angle is the workpiece law's Hankinson compression
    // (Wood Handbook: P·Q/(P·sinⁿθ + Q·cosⁿθ), n the law's compression
    // exponent): a drive across the grain (90°) reads f_c_perp exactly as
    // before, a drive along it (end grain, 0°) reads f_c_par. End grain
    // needs no branch of its own -- it enters here, and in G below.
    let sigma_drive = match solid.grain {
        Some(g) => MatterLaw::hankinson(
            law.f_c_par,
            law.f_c_perp,
            law.hankinson_n[1],
            det::acos(into.dot(g).abs().clamp(0.0, 1.0)),
        ),
        None => law.f_c_perp,
    };
    let sigma_bar = sigma_drive * SEVER_PRESSURE_RATIO;
    let tan_half = det::tan((0.5 * wedge.angle).clamp(0.02, 1.20));
    let denom = sigma_bar * m_r * engaged * (tan_half + c.friction);
    // No minimum depth: penetration tends to 0 with the blow's energy.
    let depth = (BLOW_TRANSFER * energy_useful / denom.max(1e-9))
        .sqrt()
        .clamp(0.0, 0.20);

    // Split candidate, priced against the wedge: the mode whose severance
    // progress this blow buys more of. Progress is dimensionless and
    // scale-free -- wedge depth over the solid's span along `into`, split
    // reach over its span along the grain -- so the cheaper failure mode
    // (more progress per blow, i.e. per useful joule) executes, and when
    // the glance gate above refused the bite neither mode pays (dent).
    if let Some(grain) = solid.grain {
        // Split plane contains the grain axis and `into` (degenerate when
        // they are parallel: the fallback is the wedge-opening plane).
        let cleave_normal = grain
            .cross(into)
            .normalize_or_zero()
            .max_or_any(across_edge);
        // Mode-I share of the wedge opening: the faces separate along
        // `across_edge`, the crack opens along its plane normal, and the
        // released energy goes as that projection squared (G ∝ K²). Full
        // when the edge lies along the grain on a side blow, and on end
        // grain where the fallback plane is the opening plane itself;
        // zero when the edge lies across the grain on a side blow, where
        // the opening only shears along the fibres.
        let opening = across_edge.dot(cleave_normal).abs().clamp(0.0, 1.0);
        // Fracture energy for a crack opening along `across_edge`: the
        // bond law's lerp (bonds.rs) by (opening·grain)² -- opening across
        // the fibres splits between them at g_split, opening along them
        // tears them at g_cross (J/m², both the workpiece law's).
        let open_grain = across_edge.dot(grain);
        let g_eff =
            law.g_split * (1.0 - open_grain * open_grain) + law.g_cross * open_grain * open_grain;
        // Once initiated by a wedge, a straight-grain split runs on
        // (riving): the crack area this blow's fracture share can create
        // is A = FRACTURE_SHARE·E·o²/G_eff, and its reach along the grain
        // is A divided by the split's width across the solid (m).
        let cleave_area = energy_useful * FRACTURE_SHARE * opening * opening / g_eff.max(1e-9);
        // The crack's other dimension is along `into` (perpendicular to
        // the grain): its width across the solid (m).
        let width_dir = (into - grain * into.dot(grain))
            .normalize_or_zero()
            .max_or_any(cleave_normal);
        let (grain_span, split_width) = solid.bounds().map_or((0.5, 0.22), |(lo, hi)| {
            let ext = hi - lo;
            (
                ext.x * grain.x.abs() + ext.y * grain.y.abs() + ext.z * grain.z.abs(),
                ext.x * width_dir.x.abs() + ext.y * width_dir.y.abs() + ext.z * width_dir.z.abs(),
            )
        });
        let split_reach = cleave_area / split_width.max(0.02);
        let span_into = solid.bounds().map_or(0.5, |(lo, hi)| {
            let ext = hi - lo;
            ext.x * into.x.abs() + ext.y * into.y.abs() + ext.z * into.z.abs()
        });
        if split_reach / grain_span.max(1e-9) > depth / span_into.max(1e-9) {
            // No minimum reach: crack length tends to 0 with the energy.
            let reach = split_reach.clamp(0.0, grain_span + 0.15);
            // Bounded oriented patch by construction (M1): see `patch::cleave_extent`.
            let extent = cleave_extent(
                hit.point,
                into,
                edge,
                grain,
                cleave_normal,
                reach,
                split_width,
            );
            return Ok(SolidCut::Plane {
                point: hit.point,
                normal: cleave_normal,
                kerf: 0.0012,
                extent: Some(extent),
                // Cleaving opens the wood along the grain: a split face (long grain).
                surface: FaceSurface::Split,
            });
        }
    }

    Ok(SolidCut::Wedge {
        point: hit.point,
        into,
        edge,
        depth,
        half_angle,
        half_width,
        surface: FaceSurface::CutWood,
    })
}

/// Stroke energy (J) of one tick of a dragged/pushed contact (research
/// `g3-drafting-jig` §4 step 6, ADR-00XX): the hand's travel (m) along
/// the stroke times the lesser of the contact's resisting force and the
/// arms' force `arm_n` (N, the carry law's strength) — so feed emerges
/// from hand speed against resistance, never a scripted rate, and the
/// same `apply_contact` sizing prices the cut. Resisting force:
/// - toothed: `u_saw · kerf · depth_engaged`, floored at tooth pitch;
/// - wedge: `2·σ̄·m_r·L_eng·(tan(θ/2)+μ)·bite` (the driving integral's derivative).
///
/// Other profiles price 0; zero/non-finite travel or arm prices
/// nothing. The rip factor stays in `plan`: same force, wood yields more.
pub(super) fn stroke_energy(
    law: &MatterLaw,
    profile: ContactProfile,
    friction: f64,
    engaged_m: f64,
    edge_span_m: f64,
    travel_m: f64,
    arm_n: f64,
) -> f64 {
    let gt_zero = |v: f64| v.partial_cmp(&0.0) == Some(std::cmp::Ordering::Greater);
    if !gt_zero(travel_m) || !gt_zero(arm_n) {
        return 0.0;
    }
    let resist_n = match profile {
        ContactProfile::Toothed { kerf, pitch, .. } => {
            law.u_saw.max(1.0) * kerf.max(0.0) * engaged_m.max(pitch.max(0.0))
        }
        ContactProfile::Wedge(wedge) => {
            if wedge.length <= 0.0 || engaged_m <= 0.0 {
                return 0.0;
            }
            let engaged_edge = wedge.length.min(edge_span_m.max(0.0)).max(0.005);
            let sigma_bar = law.f_c_perp.max(0.0) * SEVER_PRESSURE_RATIO;
            let tan_half = det::tan((0.5 * wedge.angle).clamp(0.02, 1.20));
            2.0 * sigma_bar
                * edge_multiplier(wedge.radius)
                * engaged_edge
                * (tan_half + friction.max(0.0))
                * engaged_m
        }
        ContactProfile::Blunt { .. } | ContactProfile::Auger { .. } => return 0.0,
    };
    if !resist_n.is_finite() || resist_n <= 0.0 {
        0.0
    } else {
        resist_n.min(arm_n) * travel_m
    }
}
