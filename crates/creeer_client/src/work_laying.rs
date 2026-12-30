//! Where the tool in hand would be laid if the button were pressed now (`work_frame.rs`), and how it is
//! held there.

use super::wood::{facing, laid_on};
use super::*;
use crate::planet_view::PlanetView;
use creeer_render::Camera;

/// A knife is held so with the wood nearer its tip than its handle, so far from its middle (a share of
/// its length): the fist is not before the cut then.
const TO_ITS_TIP: f64 = 0.2;

impl PlanetView {
    /// Where the blade in hand (or the hand, over a drawing) would be laid where the crosshair is.
    pub(super) fn would_lay(&self, camera: &Camera) -> Option<(Blade, Lie, bool)> {
        let c = &self.session.connection;
        let target = self.aimed_now(camera).filter(|t| t.in_reach)?;
        let blade = blade_in_hand(c).or_else(|| palm::over(c, target.aimed.body?))?;
        let look = (camera.forward(), c.avatar()?.position.normalize());
        let (body, on) = (target.aimed.body?, target.aimed.point);
        let mut lie = laid_on(c, body, on, look, blade.edge.pushed)?;
        let over = (!blade.is_point() && blade.edge.bit.is_none())
            .then(|| standing::over(c, &lie, look))
            .flatten();
        // (A file goes across what stands there too, but where it is aimed.)
        if let Some(over) = over.filter(|_| blade.files()) {
            lie.along = over.along;
            return Some((blade, lie, true));
        }
        // (So does a knife, over all of it, if it is aimed at by a side of that; else it is laid flat.)
        if blade.edge.pushed {
            let across = over.map(|over| Lie {
                along: over.along,
                on: lie.on
                    + over.along
                        * ((over.on - lie.on).dot(over.along) - TO_ITS_TIP * blade.edge.length),
                ..lie
            });
            let across = across.filter(|l| self.file_at(&blade, l).is_some());
            return Some((blade, across.unwrap_or(lie), across.is_some()));
        }
        Some((blade, over.unwrap_or(lie), over.is_some() || blade.files()))
    }
}

/// How a blade laid at `lie` by someone at `centre` is held: what the mouse's up is on the
/// wood, and, if it is pushed, which way it goes first.
pub(super) fn held(
    blade: &Blade,
    (lie, stands): (&Lie, bool),
    camera: &Camera,
    centre: DVec3,
) -> (DVec3, Option<Push>) {
    let away = || facing(-lie.into, (camera.forward(), centre.normalize())).unwrap_or(lie.along);
    if !blade.edge.pushed || stands {
        let facing = if blade.palm || blade.edge.bit.is_some() {
            away()
        } else {
            lie.along
        };
        return (facing, None);
    }
    let facing = away();
    let push = Push::new(lie, facing.cross(-lie.into));
    (facing, Some(push))
}
