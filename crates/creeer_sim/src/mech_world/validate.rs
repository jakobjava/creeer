//! The boundary every mechanical spec crosses (player command, attach, save restore):
//! finite, positive, physically sane-or-refused (mech #2). A zero-tooth gear would make a
//! mesh ratio of zero and inf/NaN torques; a negative pulley radius a negative capstan
//! capacity (energy created); a negative axle length a `clamp` panic. Anything here could
//! also arrive from a crafted save, so restore sanitises through the same checks and drops
//! what fails, rather than refusing the whole load.

use super::types::{BeltLink, MechKind, MechPart, RotorGeom};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

/// A head-material id worth resolving against pack data (GS-13): a short
/// printable name. Whether the packs carry the row is the server's law
/// lookup at the contact, not this boundary's business (an unknown row
/// simply never cuts); an empty or absurd id is refused here.
fn checked_head(material: &str) -> Option<String> {
    let ok =
        !material.is_empty() && material.len() <= 64 && material.chars().all(|c| !c.is_control());
    ok.then(|| material.to_owned())
}

/// The thinnest shaft there is (its radius, m): what goes into the smallest bit's hole.
pub(super) const THINNEST: f64 = 0.005;

/// `value` if finite and within `[lo, hi]`, else `None`.
fn in_range(value: f64, lo: f64, hi: f64) -> Option<f64> {
    (value.is_finite() && (lo..=hi).contains(&value)).then_some(value)
}

/// `value` clamped to `[lo, hi]` if finite, else `fallback`.
pub(super) fn finite_or_clamp(value: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        fallback
    }
}

/// The kind with every field finite and in a sane physical range, or `None` to refuse it.
/// Ranges are generous next to what the stock panel offers (gears 8–32 teeth, pulleys
/// 0.12–0.30 m); a saw kerf is clamped to the real steel-blade range, as before.
pub(super) fn validated_kind(kind: MechKind) -> Option<MechKind> {
    Some(match kind {
        MechKind::Axle { radius, length } => MechKind::Axle {
            radius: in_range(radius, THINNEST, 0.5)?,
            length: in_range(length, 0.05, 4.0)?,
        },
        MechKind::Gear { radius, teeth } => MechKind::Gear {
            radius: in_range(radius, 0.01, 1.0)?,
            teeth: (1..=1000).contains(&teeth).then_some(teeth)?,
        },
        MechKind::Pulley { radius } => MechKind::Pulley {
            radius: in_range(radius, 0.01, 1.0)?,
        },
        MechKind::Crank { arm_radius } => MechKind::Crank {
            arm_radius: in_range(arm_radius, 0.02, 2.0)?,
        },
        MechKind::Blades {
            count,
            length,
            chord,
            pitch,
            rotor,
        } => {
            if !(1..=64).contains(&count) || !pitch.is_finite() {
                return None;
            }
            // Pitch is an angle: keep its equivalent in (−π, π].
            let norm = |a: f64| {
                let a = a.rem_euclid(TAU);
                if a > std::f64::consts::PI { a - TAU } else { a }
            };
            // Pocket geometry: 1–64 pockets (a rim more crowded than that is
            // a fairy tale), 1 litre to 2 m³ a pocket, and a spill arc of at
            // most a quarter turn — an arc past that empties nothing sanely.
            let rotor = match rotor {
                RotorGeom::Sail => RotorGeom::Sail,
                RotorGeom::Float => RotorGeom::Float,
                RotorGeom::Pocket {
                    pockets,
                    pocket_volume,
                    spill_angle,
                } => {
                    if !(1..=64).contains(&pockets) || !spill_angle.is_finite() {
                        return None;
                    }
                    RotorGeom::Pocket {
                        pockets,
                        pocket_volume: in_range(pocket_volume, 0.001, 2.0)?,
                        spill_angle: in_range(norm(spill_angle), 0.01, std::f64::consts::PI / 2.0)?,
                    }
                }
            };
            MechKind::Blades {
                count,
                length: in_range(length, 0.05, 5.0)?,
                chord: in_range(chord, 0.01, 2.0)?,
                pitch: norm(pitch),
                rotor,
            }
        }
        MechKind::Winch { radius, max_rope } => MechKind::Winch {
            radius: in_range(radius, 0.01, 1.0)?,
            max_rope: in_range(max_rope, 0.1, 200.0)?,
        },
        MechKind::Cam {
            lift,
            hammer_mass,
            arm_len,
            head_material,
        } => MechKind::Cam {
            lift: in_range(lift, 0.01, 2.0)?,
            hammer_mass: in_range(hammer_mass, 0.1, 1000.0)?,
            arm_len: in_range(arm_len, 0.05, 5.0)?,
            head_material: checked_head(&head_material)?,
        },
        MechKind::CrankPin { offset } => MechKind::CrankPin {
            offset: in_range(offset, 0.01, 2.0)?,
        },
        MechKind::Slider { mass, pitman_len } => MechKind::Slider {
            mass: in_range(mass, 0.1, 1000.0)?,
            pitman_len: in_range(pitman_len, 0.05, 5.0)?,
        },
        MechKind::Saw {
            radius,
            kerf,
            pitch,
            head_material,
        } => MechKind::Saw {
            radius: in_range(radius, 0.01, 1.0)?,
            // A kerf is a width: any finite positive one clamps into the steel range.
            kerf: (kerf.is_finite() && kerf > 0.0).then_some(kerf.clamp(0.0015, 0.008))?,
            // Tooth pitch (m): hand teeth are 3–8 mm, a circular blade's rim
            // pitch runs ~10–55 mm (80T to 24T on Ø254–560 mm); 1 mm to
            // 0.5 m covers every real blade with room, and refuses nonsense.
            pitch: in_range(pitch, 0.001, 0.5)?,
            head_material: checked_head(&head_material)?,
        },
    })
}

/// Restored parts that can safely exist: valid kinds, finite poses and live state, unique
/// nonzero ids, and attachments whose parent axle survived. Live spin state that is not
/// finite resets to rest; a rope out beyond its drum's rope clamps to it.
pub(super) fn sanitize_parts(parts: Vec<MechPart>) -> Vec<MechPart> {
    let mut by_id: BTreeMap<u32, MechPart> = BTreeMap::new();
    for mut p in parts {
        if p.id == 0 || by_id.contains_key(&p.id) {
            continue;
        }
        let Some(kind) = validated_kind(p.kind) else {
            continue;
        };
        p.kind = kind;
        if !p.local_pos.is_finite() || !p.world_pos.is_finite() {
            continue;
        }
        let unit = |v: creeer_math::glam::DVec3| {
            v.is_finite() && v.length_squared() > 1e-12 && v.length().is_finite()
        };
        if !unit(p.local_axis) || !unit(p.world_axis) {
            continue;
        }
        p.local_axis = p.local_axis.normalize();
        p.world_axis = p.world_axis.normalize();
        p.along = if p.along.is_finite() { p.along } else { 0.0 };
        // A slider's `angle` is a translation (m, may be negative): kept as
        // saved when finite; a rotary angle wraps to `[0, 2π)`.
        p.angle = if p.angle.is_finite() {
            if matches!(p.kind, MechKind::Slider { .. }) {
                p.angle
            } else {
                p.angle.rem_euclid(TAU)
            }
        } else {
            0.0
        };
        p.speed = if p.speed.is_finite() { p.speed } else { 0.0 };
        p.torque = if p.torque.is_finite() { p.torque } else { 0.0 };
        p.rope_out = match p.kind {
            MechKind::Winch { max_rope, .. } if p.rope_out.is_finite() => {
                p.rope_out.clamp(0.0, max_rope)
            }
            _ => 0.0,
        };
        p.tension = if p.tension.is_finite() && p.tension > 0.0 {
            p.tension
        } else {
            0.0
        };
        p.cam_lift = if p.cam_lift.is_finite() {
            p.cam_lift.clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.cam_peak = if p.cam_peak.is_finite() {
            p.cam_peak.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if p.hooked.is_some_and(|(e, _)| e == 0) {
            p.hooked = None;
        }
        by_id.insert(p.id, p);
    }
    let axle_len: BTreeMap<u32, f64> = by_id
        .values()
        .filter_map(|p| match p.kind {
            MechKind::Axle { length, .. } => Some((p.id, length)),
            _ => None,
        })
        .collect();
    by_id.retain(|id, p| {
        if p.kind.is_axle() {
            p.axle.is_none()
        } else {
            match p.axle {
                Some(parent) if parent != *id => match axle_len.get(&parent) {
                    Some(&length) => {
                        let half = 0.5 * length;
                        p.along = p.along.clamp(-half, half);
                        true
                    }
                    None => false,
                },
                _ => false,
            }
        }
    });
    by_id.into_values().collect()
}

/// Restored belts between surviving pulleys on different axles, with finite, clamped
/// pretension and friction.
pub(super) fn sanitize_belts(belts: Vec<BeltLink>, parts: &[MechPart]) -> Vec<BeltLink> {
    let by_id: BTreeMap<u32, &MechPart> = parts.iter().map(|p| (p.id, p)).collect();
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    belts
        .into_iter()
        .filter_map(|mut b| {
            if b.id == 0 || !seen.insert(b.id) || !b.pretension.is_finite() || !b.mu.is_finite() {
                return None;
            }
            let (pa, pb) = (by_id.get(&b.a)?, by_id.get(&b.b)?);
            if !matches!(pa.kind, MechKind::Pulley { .. })
                || !matches!(pb.kind, MechKind::Pulley { .. })
                || pa.axle.is_none()
                || pa.axle == pb.axle
            {
                return None;
            }
            b.pretension = b.pretension.clamp(20.0, 5_000.0);
            b.mu = b.mu.clamp(0.1, 1.2);
            // A kept belt whose loop length is missing/degenerate (older saves) sizes
            // itself to the restored span, as it was linked.
            if !(b.length.is_finite() && b.length > 0.0) {
                let (ra, rb) = match (&pa.kind, &pb.kind) {
                    (MechKind::Pulley { radius: ra }, MechKind::Pulley { radius: rb }) => {
                        (*ra, *rb)
                    }
                    _ => return None,
                };
                b.length =
                    super::types::belt_loop_length((pb.world_pos - pa.world_pos).length(), ra, rb);
            }
            Some(b)
        })
        .collect()
}
