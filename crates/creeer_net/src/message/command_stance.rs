//! Work surface frame measured by the server for a player's bench stance.

use crate::entity::EntityId;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// A work surface as the server measured it for a player's stance (the bench
/// view's anchor): the solid, the aim projected on its plane and the plane's
/// normal and principal axis (world frame), and how far the surface runs
/// along that axis either way from the point (m). Carried by
/// [`super::ServerMessage::Stance`]; the client aims the bench camera from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StanceView {
    pub body: EntityId,
    pub point: DVec3,
    pub up: DVec3,
    pub tangent: DVec3,
    pub span_min: f64,
    pub span_max: f64,
}

impl Encode for StanceView {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.body);
        w.put(&self.point);
        w.put(&self.up);
        w.put(&self.tangent);
        w.f64(self.span_min);
        w.f64(self.span_max);
    }
}

impl Decode for StanceView {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            body: r.get()?,
            point: r.get()?,
            up: r.get()?,
            tangent: r.get()?,
            span_min: r.f64()?,
            span_max: r.f64()?,
        })
    }
}
