//! Per-rotor flow samples for the server tick (g3-rotor-flow): each rotor's
//! surveyed surroundings, built beside the mechanical runtime in `mech.rs`.

use super::*;
use creeer_math::glam::DVec3;
use creeer_sim::mech_world::{MechKind, RotorFlow};

impl ServerWorld {
    /// Per-rotor flow samples for this tick (g3-rotor-flow): each rotor's own
    /// surveyed surroundings — the sky's wind and air density at the rotor in
    /// air, or still ocean water below the sea surface (zero velocity, the
    /// ocean's density, and the depth of water over the wheel's lowest
    /// point). The sea is still: no current is invented for it. A carved
    /// stream has no flow field to survey yet, and a flume link samples from
    /// its pipe network (`flume_flow_sample` in `creeer_sim`) once leats are
    /// built matter; until a survey exists a rotor gets still fluid, never a
    /// tuned constant.
    pub(super) fn rotor_flow_samples(&self) -> Vec<RotorFlow> {
        let planet = self.terrain.planet();
        let ocean = planet.ocean;
        self.mech
            .world
            .parts()
            .filter_map(|p| {
                let MechKind::Blades { length: radius, .. } = p.kind else {
                    return None;
                };
                let centre = p.world_pos.length();
                if let Some(sea) = ocean {
                    let sea_radius = planet.datum.radius(p.world_pos);
                    if centre < sea_radius {
                        return Some(RotorFlow {
                            part: p.id,
                            velocity: DVec3::ZERO,
                            density: sea.density,
                            discharge: 0.0,
                            head: 0.0,
                            immersion: (sea_radius - (centre - radius)).clamp(0.0, 2.0 * radius),
                        });
                    }
                }
                let (wind, density) = self
                    .surroundings
                    .sky
                    .as_ref()
                    .map_or((DVec3::ZERO, 1.225), |sky| {
                        (sky.wind, sky.air(p.world_pos).density)
                    });
                Some(RotorFlow {
                    part: p.id,
                    velocity: wind,
                    density,
                    discharge: 0.0,
                    head: 0.0,
                    immersion: 0.0,
                })
            })
            .collect()
    }
}
