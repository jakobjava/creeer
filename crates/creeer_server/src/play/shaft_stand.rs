//! A stand with a shaft to try a cut cog on (ADR-0166), beside the bench of `--drawing`: two posts,
//! the shaft through both, its free end towards whoever comes from the bench, a crank behind.
//! Staging only: the shaft is as thick as goes in the hole the brace bores (25 mm); in play it is
//! a stick the player makes, in bearings they bore.

use super::cog::CogSite;
use crate::ServerWorld;
use crate::world::sawmill_preview::stage::{frame_quat, solid_box};
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::{Command, MechCommand, MechSpec};
use creeer_sim::solid::FaceSurface;

/// How far beside the bench's middle it stands, how high the shaft is, and how thick (m).
const EAST: f64 = 1.35;
pub const HIGH: f64 = 1.05;
pub const RADIUS: f64 = 0.012;
/// Where the shaft begins and ends (m north of the bench's middle: its free end first), where the
/// posts stand, and where the crank is.
pub const FROM: f64 = -0.30;
const TO: f64 = 0.62;
const POSTS: [f64; 2] = [0.08, 0.44];
const CRANK: (f64, f64) = (0.60, 0.17);
/// A post is so broad and thick, and stands so high over the shaft (m).
const POST: (f64, f64) = (0.10, 0.06);
const OVER: f64 = 0.07;

/// Where the things of the stand are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stand {
    pub posts: Vec<EntityId>,
    pub shaft: u32,
    pub crank: u32,
}

/// The shaft's middle line at `north` (m), in the world.
pub fn on_shaft(site: &CogSite, north: f64) -> DVec3 {
    site.at(EAST, HIGH, north)
}

/// Sets it up beside the bench of `site`.
///
/// # Errors
/// If the shaft or the crank cannot be mounted.
pub fn set_up(w: &mut ServerWorld, site: &CogSite) -> Result<Stand, String> {
    let (up, turn) = (site.up(), frame_quat(site.east, site.up(), site.north));
    let posts: Vec<EntityId> = POSTS
        .iter()
        .map(|&north| {
            let top = on_shaft(site, north) + up * OVER;
            let foot = w.ground_under(top);
            let size = DVec3::new(POST.0, (top - foot).dot(up), POST.1);
            let cut = FaceSurface::CutWood;
            let middle = top - up * (0.5 * size.y);
            solid_box(w, size, "spruce_c24", cut, middle, turn, true)
        })
        .collect();
    let newest = |w: &ServerWorld| w.mech_view().parts.iter().map(|p| p.id).max();
    let mount = MechCommand::MountAxle {
        host: Some(posts[0]),
        at: on_shaft(site, 0.5 * (FROM + TO)),
        axis: site.north,
        radius: RADIUS,
        length: TO - FROM,
    };
    let staged = std::mem::replace(&mut w.creative, true);
    w.apply(&Command::Mech(mount), None)?;
    let shaft = newest(w).ok_or("no shaft")?;
    let crank = MechCommand::Attach {
        axle: shaft,
        spec: MechSpec::Crank {
            arm_radius: CRANK.1,
        },
        along: CRANK.0 - 0.5 * (FROM + TO),
    };
    w.apply(&Command::Mech(crank), None)?;
    w.creative = staged;
    let crank = newest(w).ok_or("no crank")?;
    Ok(Stand {
        posts,
        shaft,
        crank,
    })
}
