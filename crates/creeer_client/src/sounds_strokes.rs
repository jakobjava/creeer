//! What a blade at work sounds like (ADR-0037): each stroke the player's hand makes (`work_heard.rs`)
//! put to the synthesis (`creeer_audio::teeth`) by its quantities alone. A toothed thing rasps in time
//! with its teeth, a smooth edge hisses and tears; the piece it works rings with it.

use crate::sounds::{Heard, Sounds};
use crate::work_view::Working;
use creeer_audio::VoiceSpec;
use creeer_audio::events::Body;
use creeer_audio::library::Library;
use creeer_audio::teeth::{Stroke, edged, toothed};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{EntityId, Kind};
use creeer_server::Connection;

/// The key a stroke's sound goes by (a hand makes one at a time).
const KEY: u64 = 0x5354_524F_4B45;

/// The piece at work, as it was when the sound of it began: a cut changes its ring by less than is
/// heard, and to look a piece over for each stroke costs more than to sound it.
#[derive(Clone, Debug)]
pub(crate) struct Worked {
    body: EntityId,
    toothed: bool,
    material: String,
    half: DVec3,
    middle: DVec3,
    mass: f64,
    /// What it was last told to sound as.
    sounds: Working,
}

impl Worked {
    fn of(c: &Connection, w: Working) -> Option<Self> {
        let solid = c.solids.get(&w.body)?;
        let Kind::Solid(told) = c.kinds.get(&w.body)? else {
            return None;
        };
        let (lo, hi) = solid.bounds()?;
        Some(Self {
            body: w.body,
            toothed: w.pitch > 0.0,
            material: solid.material.clone(),
            half: 0.5 * (hi - lo),
            middle: 0.5 * (lo + hi),
            mass: told.matter.mass,
            sounds: w,
        })
    }

    /// Its sound now, the piece lying so.
    fn spec(&self, lib: &Library, (p, q): (DVec3, DQuat), seed: u64) -> Option<VoiceSpec> {
        let w = &self.sounds;
        // (A material that is not in the data is its fault, and silent, never another's sound.)
        let matter = lib.matter(&self.material)?;
        let piece = Body::boxed(matter, self.half, (p + q * self.middle, q), Some(self.mass));
        let stroke = Stroke {
            speed: w.speed,
            spacing: w.pitch,
            force: w.force,
            width: w.width,
        };
        let of = if self.toothed { toothed } else { edged };
        Some(of(lib, &piece, None, &stroke, (w.at, w.along), KEY, seed))
    }
}

impl Sounds {
    /// The blade in the player's hand going through something: begun, changed or stopped.
    pub(crate) fn strokes(&mut self, h: &Heard<'_>) {
        let was = self.worked.take();
        let still =
            |w: &Working, was: &Worked| w.body == was.body && (w.pitch > 0.0) == was.toothed;
        let Some(w) = h.working else {
            return self.falls_still(was);
        };
        let went_on = was.as_ref().is_some_and(|was| still(&w, was));
        if let Some(was) = was.as_ref().filter(|was| went_on && was.sounds == w) {
            self.worked = Some(was.clone());
            return;
        }
        let mut now = match was {
            Some(was) if went_on => was,
            was => {
                self.falls_still(was);
                let Some(now) = Worked::of(h.connection, w) else {
                    return;
                };
                now
            }
        };
        now.sounds = w;
        let seed = self.next_seed();
        let lies = crate::sounds_things::pose(h.connection, w.body);
        let spec = (self.lib.as_ref().zip(lies)).and_then(|(lib, lies)| now.spec(lib, lies, seed));
        let Some(spec) = spec else {
            return self.falls_still(went_on.then_some(now));
        };
        if !went_on {
            self.play(spec, h.ears.0);
        } else if let Some(out) = &mut self.out {
            out.change(KEY, spec.excite, spec.at);
        }
        self.worked = Some(now);
    }

    fn falls_still(&mut self, was: Option<Worked>) {
        if let (Some(_), Some(out)) = (was, &mut self.out) {
            out.stop(KEY);
        }
    }
}
