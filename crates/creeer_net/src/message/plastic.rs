//! A structure's lasting change of shape, as the server tells it.

use crate::entity::tenths;
use crate::quant::Quantised;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// Rectangular cross-section of a structure member: `[half_y, half_z]` (m) and section `y` axis
/// in node 0's frame.
pub type MemberBox = ([f64; 2], DVec3);

/// A structure's lasting change of shape: nodes now elsewhere relative to node 0 (in its
/// frame; an index past its nodes is a node new to it: a member buckling splits in two),
/// its members anew if they changed, and members now broken.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plastic {
    /// Nodes moved for good: index and where they are now (1/16384 m).
    pub nodes: Vec<(u32, Quantised)>,
    /// All its members, if they changed (a member split where it buckles).
    pub members: Option<Vec<[u32; 2]>>,
    /// Members broken (in the members as they are now).
    pub broken: Vec<u32>,
    /// How many nodes it has now (G2.5: pieces that fell apart took theirs with them).
    pub node_count: u32,
    /// Its members' radii as drawn, when its members changed (G2.3: 0 a joint).
    pub radii: Option<Vec<f64>>,
    /// Its members' rectangular cross-sections, when its members changed (`None` = round/joint).
    pub boxes: Option<Vec<Option<MemberBox>>>,
}

pub(crate) fn encode_boxes(w: &mut Writer, boxes: &[Option<MemberBox>], count: usize) {
    if !boxes.iter().take(count).any(Option::is_some) {
        w.u8(0);
        return;
    }
    w.u8(1);
    for k in 0..count {
        match boxes.get(k).copied().flatten() {
            None => w.u8(0),
            Some(([hy, hz], y)) => {
                w.u8(1);
                w.varint(tenths(hy));
                w.varint(tenths(hz));
                let q = |c: f64| {
                    #[allow(clippy::cast_possible_truncation)] // clamped to [-127, 127]
                    let v = (c.clamp(-1.0, 1.0) * 127.0).round() as i8;
                    v.to_le_bytes()[0]
                };
                w.u8(q(y.x));
                w.u8(q(y.y));
                w.u8(q(y.z));
            }
        }
    }
}

pub(crate) fn decode_boxes(
    r: &mut Reader<'_>,
    count: usize,
) -> Result<Vec<Option<MemberBox>>, DecodeError> {
    match r.u8()? {
        0 => return Ok(vec![None; count]),
        1 => {}
        _ => return Err(r.error("bad member boxes flag")),
    }
    if count > r.remaining() {
        return Err(r.error("truncated member boxes"));
    }
    (0..count)
        .map(|_| match r.u8()? {
            0 => Ok(None),
            1 => {
                let hy = r.varint()? as f64 * 1e-4;
                let hz = r.varint()? as f64 * 1e-4;
                let axis = DVec3::new(
                    f64::from(i8::from_le_bytes([r.u8()?])),
                    f64::from(i8::from_le_bytes([r.u8()?])),
                    f64::from(i8::from_le_bytes([r.u8()?])),
                )
                .normalize_or(DVec3::Y);
                Ok(Some(([hy, hz], axis)))
            }
            _ => Err(r.error("bad member section tag")),
        })
        .collect()
}

impl Encode for Plastic {
    fn encode(&self, w: &mut Writer) {
        w.varint(self.nodes.len() as u64);
        for (node, at) in &self.nodes {
            w.varint(u64::from(*node));
            at.write(w, Quantised::default());
        }
        match &self.members {
            None => w.u8(0),
            Some(members) => {
                w.u8(1);
                w.varint(members.len() as u64);
                for [a, b] in members {
                    w.varint(u64::from(*a));
                    w.varint(u64::from(*b));
                }
            }
        }
        w.varint(self.broken.len() as u64);
        for member in &self.broken {
            w.varint(u64::from(*member));
        }
        w.varint(u64::from(self.node_count));
        match &self.radii {
            None => w.u8(0),
            Some(radii) => {
                w.u8(1);
                w.varint(radii.len() as u64);
                for r in radii {
                    w.varint(tenths(*r));
                }
            }
        }
        match &self.boxes {
            None => w.u8(0),
            Some(boxes) => {
                w.u8(1);
                w.varint(boxes.len() as u64);
                encode_boxes(w, boxes, boxes.len());
            }
        }
    }
}

impl Decode for Plastic {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let mut nodes = Vec::with_capacity(r.count(4)?);
        for _ in 0..nodes.capacity() {
            let node = u32::try_from(r.varint()?).map_err(|_| r.error("node index too large"))?;
            nodes.push((node, Quantised::read(r, Quantised::default())?));
        }
        let members = match r.u8()? {
            0 => None,
            1 => {
                let mut list = Vec::with_capacity(r.count(2)?);
                for _ in 0..list.capacity() {
                    let a =
                        u32::try_from(r.varint()?).map_err(|_| r.error("node index too large"))?;
                    let b =
                        u32::try_from(r.varint()?).map_err(|_| r.error("node index too large"))?;
                    list.push([a, b]);
                }
                Some(list)
            }
            _ => return Err(r.error("bad members flag")),
        };
        let mut broken = Vec::with_capacity(r.count(1)?);
        for _ in 0..broken.capacity() {
            broken.push(u32::try_from(r.varint()?).map_err(|_| r.error("member index too large"))?);
        }
        let node_count = u32::try_from(r.varint()?).map_err(|_| r.error("node count too large"))?;
        let radii = match r.u8()? {
            0 => None,
            1 => {
                let count = r.count(1)?;
                Some(
                    (0..count)
                        .map(|_| Ok(r.varint()? as f64 * 1e-4))
                        .collect::<Result<Vec<_>, DecodeError>>()?,
                )
            }
            _ => return Err(r.error("bad radii flag")),
        };
        let boxes = match r.u8()? {
            0 => None,
            1 => {
                let count = usize::try_from(r.varint()?)
                    .ok()
                    .filter(|&n| n <= 1_000_000)
                    .ok_or_else(|| r.error("box count too large"))?;
                Some(decode_boxes(r, count)?)
            }
            _ => return Err(r.error("bad boxes flag")),
        };
        Ok(Self {
            nodes,
            members,
            broken,
            node_count,
            radii,
            boxes,
        })
    }
}
