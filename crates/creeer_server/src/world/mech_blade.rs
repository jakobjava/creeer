//! A powered disc against matter (ADR-0126): solid where the matter is not yet removed,
//! standing or turning. Its rim and its two faces hold a body off with one-sided springs
//! solved in the physics step (struts); how hard they pressed is the drag on its shaft in the
//! next, and the work of that drag is all the work it cuts with (`mech_saw.rs`). Matter already
//! removed lets it stand in its kerf because the solid's own cells are what it is held against.
//! Nothing here knows a material or a machine: any workable body, any disc.

use super::contact_work::WorkFrame;
use super::*;
use creeer_math::glam::DVec3;
use creeer_physics::world::strut::Strut;
use creeer_sim::mech_world::{MechKind, MountHost, SawDrag};
use creeer_sim::solid::SolidBody;
use creeer_sim::solid::disc::Disc;
use creeer_sim::solid::work::{KerfBite, sawing_energy};

mod hold;

/// The disc's body behind its teeth, as a part of the kerf they cut: teeth are set to cut
/// wider than the plate so it runs free in its own kerf (common blades: 1.8 in 2.8 mm to 2.2
/// in 3.2 mm).
const PLATE: f64 = 0.67;
/// How far off matter is already watched (m), beyond what it moves in a tick.
const MARGIN: f64 = 0.02;
/// The depth of one bite (m): the work is saved up until it pays for it, and the matter sinks
/// by what is saved meanwhile.
pub(super) const BITE: f64 = 1e-3;
/// How near the rim matter counts as touching it (m).
const SLACK: f64 = 2e-3;

/// A blade as its part stands now (world).
#[derive(Clone, Debug)]
pub(super) struct Blade {
    pub(super) id: u32,
    pub(super) host: MountHost,
    pub(super) disc: Disc,
    pub(super) kerf: f64,
    pub(super) pitch: f64,
    pub(super) head: String,
    pub(super) speed: f64,
}

/// What a blade and a body on it have between them, from tick to tick.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Press {
    /// Force of the rim (N), and the moment arm sum of the faces' (N·m, before friction).
    rim: f64,
    faces: f64,
    /// The pair's friction.
    friction: f64,
    /// The part of the drag's work done on matter at the rim.
    share: f64,
    /// Work done on the matter at the rim and not yet used up in a bite (J).
    pub(super) saved: f64,
    /// How deep the matter has sunk on that work (m), and how deep in it was met.
    sunk: f64,
    met: f64,
}

/// Every blade's contacts (runtime only: they are measured anew after a load).
#[derive(Debug, Default)]
pub(super) struct Blades {
    pub(super) press: std::collections::BTreeMap<(u32, EntityId), Press>,
    /// This step's struts: the contact, the moment arm of a face's (none: the rim's).
    struts: Vec<((u32, EntityId), Option<f64>, Strut)>,
}

/// A bite planned: in the world, with the work it takes and the way to look for the matter.
pub(super) struct Bite {
    pub(super) kerf: KerfBite,
    pub(super) work: f64,
    /// Volume of kerf per depth of it over the matter met (m²).
    pub(super) volume_per_depth: f64,
    pub(super) aim: DVec3,
}

impl ServerWorld {
    /// The blade part `id` is, if it is one.
    pub(super) fn blade(&self, id: u32) -> Option<Blade> {
        let part = self.mech.world.part(id)?;
        let MechKind::Saw {
            radius,
            kerf,
            pitch,
            head_material,
        } = &part.kind
        else {
            return None;
        };
        Some(Blade {
            id,
            host: part.host,
            disc: Disc {
                centre: part.world_pos,
                axis: part.world_axis.normalize_or(DVec3::X),
                radius: *radius,
                thickness: kerf * PLATE,
            },
            kerf: *kerf,
            pitch: *pitch,
            head: head_material.clone(),
            speed: part.speed,
        })
    }

    /// The drag on each blade's shaft of what pressed on it in the last step.
    pub(super) fn blade_drags(&self) -> Vec<SawDrag> {
        (self.mech.blades.press.iter())
            .filter_map(|(&(saw_id, body), p)| {
                let blade = self.blade(saw_id)?;
                let torque = p.friction * (p.rim * blade.disc.radius + p.faces);
                (torque > 0.0).then_some(SawDrag {
                    saw_id,
                    entity: body.0,
                    torque,
                })
            })
            .collect()
    }

    /// The part of the drag's work done at the rim (all of it for a contact not measured).
    pub(super) fn rim_share(&self, blade: u32, body: EntityId) -> f64 {
        (self.mech.blades.press.get(&(blade, body))).map_or(1.0, |p| p.share)
    }

    /// The next bite of `blade` into `id`: along the way to the nearest matter in its plane
    /// (or, its centre being in matter, the way `feed` it moves in), as deep as the `saved`
    /// work pays for. `None` until it pays for a whole one.
    pub(super) fn plan_bite(
        &self,
        blade: &Blade,
        id: EntityId,
        saved: f64,
        feed: DVec3,
    ) -> Option<Bite> {
        let (solid, frame, disc) = self.nearest_matter(blade, id)?;
        let rim = disc.touch(solid, SLACK).rim?;
        let (into, aim) = if rim.into == DVec3::ZERO {
            let feed = frame.local_dir(feed);
            let way = feed.reject_from_normalized(disc.axis).normalize_or_zero();
            (way, way)
        } else {
            (rim.into, (rim.within - disc.centre).normalize_or_zero())
        };
        if into == DVec3::ZERO {
            return None;
        }
        let each = self.work_per_depth(blade, solid, &disc, into)?;
        let (floor, length) = disc.engaged(solid, into, 0.5 * BITE)?;
        // (At most a few bites' depth at once: the length met is measured at the first.)
        let depth = (saved / each).min(4.0 * BITE);
        (depth >= BITE).then(|| Bite {
            kerf: KerfBite {
                start: frame.world_point(disc.centre + into * floor),
                into: frame.world_dir(into),
                axis: frame.world_dir(disc.axis),
                depth,
                half_length: disc.radius,
            },
            work: depth * each,
            volume_per_depth: blade.kerf * length.max(BITE),
            aim: frame.world_dir(aim),
        })
    }

    /// Work (J) per depth (m) of kerf into `solid` along `into`, over the matter met there.
    fn work_per_depth(
        &self,
        blade: &Blade,
        solid: &SolidBody,
        disc: &Disc,
        into: DVec3,
    ) -> Option<f64> {
        let law = self.workpiece_law_solid(solid)?;
        let (_, length) = disc.engaged(solid, into, 0.5 * BITE)?;
        let each = sawing_energy(solid, &law, into, blade.pitch) * blade.kerf * length.max(BITE);
        (each > 0.0 && each.is_finite()).then_some(each)
    }

    /// The solid of `id` whose matter in the blade's plane is nearest its centre, with its
    /// frame and the disc in it.
    fn nearest_matter(&self, blade: &Blade, id: EntityId) -> Option<(&SolidBody, WorkFrame, Disc)> {
        self.matter_frames(id, blade.disc.centre)
            .into_iter()
            .filter_map(|(solid, frame)| {
                let disc = local(&blade.disc, &frame);
                let distance = disc.touch(solid, MARGIN).rim?.distance;
                Some((distance, solid, frame, disc))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, solid, frame, disc)| (solid, frame, disc))
    }
}

/// `disc` in `frame`'s own coordinates.
fn local(disc: &Disc, frame: &WorkFrame) -> Disc {
    Disc {
        centre: frame.local_point(disc.centre),
        axis: frame.local_dir(disc.axis),
        ..*disc
    }
}
