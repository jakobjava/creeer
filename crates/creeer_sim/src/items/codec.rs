//! Items and stores as written: in saves and to clients' servers (`creeer_math::codec`).

use super::{Assembly, Bulk, Edge, Form, Item, Part, Piece, Store, WorkingEnd};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

fn text(w: &mut Writer, s: &str) {
    w.bytes_with_length(s.as_bytes());
}

fn read_text(r: &mut Reader<'_>) -> Result<String, DecodeError> {
    let bytes = r.bytes_with_length()?;
    String::from_utf8(bytes.to_vec()).map_err(|_| r.error("text not UTF-8"))
}

impl Encode for Piece {
    fn encode(&self, w: &mut Writer) {
        text(w, &self.material);
        w.f64(self.density);
        match self.form {
            Form::Block { size } => {
                w.u8(0);
                w.put(&size);
            }
            Form::Ball { radius } => {
                w.u8(1);
                w.f64(radius);
            }
            Form::Rod { radius, length } => {
                w.u8(2);
                w.f64(radius);
                w.f64(length);
            }
            Form::Lump { size } => {
                w.u8(3);
                w.put(&size);
            }
        }
        w.f64(self.wall);
        w.f64(self.wear);
        match (self.edge, self.working) {
            (None, None) => w.u8(0),
            (Some(e), None) => {
                w.u8(1);
                w.put(&[e.angle, e.length, e.radius]);
            }
            (
                _,
                Some(WorkingEnd::Toothed {
                    kerf,
                    pitch,
                    length,
                    tip,
                }),
            ) => {
                w.u8(2);
                w.put(&[kerf, pitch, length, tip]);
            }
            (_, Some(WorkingEnd::Auger { radius, pitch })) => {
                w.u8(3);
                w.put(&[radius, pitch]);
            }
            (_, Some(WorkingEnd::Point { tip, mark: None })) => {
                w.u8(4);
                w.f64(tip);
            }
            // Tag 5 (save v32): a point that lays face marks — its tip
            // radius (m) and mark style (`crate::solid::marks`). Tag 4
            // above keeps writing exactly as before for plain points.
            (
                _,
                Some(WorkingEnd::Point {
                    tip,
                    mark: Some(style),
                }),
            ) => {
                w.u8(5);
                w.f64(tip);
                w.u8(style);
            }
        }
    }
}

impl Decode for Piece {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let material = read_text(r)?;
        let density = r.finite()?;
        let form = match r.u8()? {
            0 => Form::Block { size: r.get()? },
            1 => Form::Ball {
                radius: r.finite()?,
            },
            2 => Form::Rod {
                radius: r.finite()?,
                length: r.finite()?,
            },
            3 => Form::Lump { size: r.get()? },
            _ => return Err(r.error("unknown form")),
        };
        let (wall, wear) = (r.finite()?, r.finite()?);
        let (edge, working) = match r.u8()? {
            0 => (None, None),
            1 => {
                let [angle, length, radius]: [f64; 3] = r.get()?;
                (
                    Some(Edge {
                        angle,
                        length,
                        radius,
                    }),
                    None,
                )
            }
            2 => {
                let [kerf, pitch, length, tip]: [f64; 4] = r.get()?;
                (
                    None,
                    Some(WorkingEnd::Toothed {
                        kerf,
                        pitch,
                        length,
                        tip,
                    }),
                )
            }
            3 => {
                let [radius, pitch]: [f64; 2] = r.get()?;
                (None, Some(WorkingEnd::Auger { radius, pitch }))
            }
            4 => (
                None,
                Some(WorkingEnd::Point {
                    tip: r.finite()?,
                    mark: None,
                }),
            ),
            5 => {
                let tip = r.finite()?;
                let style = r.u8()?;
                if style > crate::solid::marks::MARK_CHALK {
                    return Err(r.error("unknown mark style"));
                }
                (
                    None,
                    Some(WorkingEnd::Point {
                        tip,
                        mark: Some(style),
                    }),
                )
            }
            _ => return Err(r.error("not a flag")),
        };
        // A piece with no density, no dimension or a negative wall has no body to
        // build (its hull builders expect volume): refused, never stepped.
        if density <= 0.0 || !form.valid() || wall < 0.0 {
            return Err(r.error("a piece without volume"));
        }
        Ok(Self {
            material,
            density,
            form,
            wall,
            wear,
            edge,
            working,
        })
    }
}

impl Encode for Item {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Piece(p, inside) => {
                w.u8(0);
                w.put(p);
                w.put(inside);
            }
            Self::Bulk(b) => {
                w.u8(1);
                w.f64(b.mass);
                w.varint(b.composition.len() as u64);
                for (name, f) in &b.composition {
                    text(w, name);
                    w.f64(*f);
                }
                w.f64(b.temperature);
                w.f64(b.specific_heat);
                w.f64(b.grain);
                w.f64(b.bulk_density);
                // Save 27 (protocol 52): the solid fraction trails the bulk.
                // Readers of older saves (version below 27) stop above and
                // take the bulk as all solid, as every pre-pool bulk was.
                w.f64(b.phase_fraction_solid);
            }
            Self::Made(a) => {
                w.u8(2);
                w.varint(a.parts.len() as u64);
                for p in &a.parts {
                    w.put(&p.piece);
                    w.put(&p.at);
                    w.put(&p.turn);
                }
                w.put(&a.bindings);
                w.f64(a.hold);
            }
        }
    }
}

/// The deepest an item may nest inside another (levels of `Item`). A container in honest
/// play holds a stone or a smaller crate (audit-save-net M6: load crate, then crate, then
/// its contents -- two piece levels; the kit's two walled containers cannot nest deeper:
/// a crate's inside, 0.464 m on its longest side, refuses another crate outright). Sixty-four
/// is more than thirty times that, and far below the roughly 3000 levels (~38 bytes each)
/// that overflowed a 2 MiB-stack thread. Past it the bytes are damaged, never a crash:
/// decode bounds its stack and its worst-case work (cap times the per-level cost, breadth
/// still bounded by the bytes left) before it reads anything more.
const MAX_ITEM_DEPTH: usize = 64;

/// Items at one inside level: a count, then that many items at `depth`, exactly as a
/// `Vec<Item>` is written (so honest bytes read bit for bit as before).
fn decode_items(r: &mut Reader<'_>, depth: usize) -> Result<Vec<Item>, DecodeError> {
    let n = r.count(1)?;
    let mut items = Vec::with_capacity(n);
    for _ in 0..n {
        items.push(decode_item(r, depth)?);
    }
    Ok(items)
}

fn decode_item(r: &mut Reader<'_>, depth: usize) -> Result<Item, DecodeError> {
    if depth >= MAX_ITEM_DEPTH {
        return Err(r.error("an item nested too deeply"));
    }
    Ok(match r.u8()? {
        0 => {
            let piece = r.get()?;
            let inside = decode_items(r, depth + 1)?;
            Item::Piece(piece, inside)
        }
        1 => {
            let mass = r.finite()?;
            let composition = (0..r.count(9)?)
                .map(|_| Ok((read_text(r)?, r.finite()?)))
                .collect::<Result<_, DecodeError>>()?;
            let mut bulk = Bulk {
                mass,
                composition,
                temperature: r.finite()?,
                specific_heat: r.finite()?,
                grain: r.finite()?,
                bulk_density: r.finite()?,
                phase_fraction_solid: 1.0,
            };
            // Save 27: the trailing solid fraction (older saves have
            // none: all solid). Protocol readers run at the latest
            // version and always read it. The gate is the literal 27
            // (the `spec_codec` >= 26 precedent), never the live
            // VERSION const: a future bump to 28 must still read the
            // field in v27 saves.
            if r.version() >= 27 {
                let phase = r.finite()?;
                if !(0.0..=1.0).contains(&phase) {
                    return Err(r.error("phase fraction out of range"));
                }
                bulk.phase_fraction_solid = phase;
            }
            // No mass or no density is no heap (its volume is infinite or its
            // hull empty): refused. (Split remainders of nothing are discarded
            // by their makers, never saved as a bulk.)
            if bulk.mass <= 0.0 || bulk.bulk_density <= 0.0 {
                return Err(r.error("a bulk without mass or density"));
            }
            Item::Bulk(bulk)
        }
        2 => {
            let parts: Vec<Part> = (0..r.count(40)?)
                .map(|_| {
                    Ok(Part {
                        piece: r.get()?,
                        at: r.get()?,
                        turn: r.get()?,
                    })
                })
                .collect::<Result<_, DecodeError>>()?;
            let bindings = r.get()?;
            // (The most a joint holds may be unbounded: a single piece's.)
            let hold = r.f64()?;
            if parts.is_empty() {
                return Err(r.error("a made thing of nothing"));
            }
            Item::Made(Box::new(Assembly {
                parts,
                bindings,
                hold,
            }))
        }
        _ => return Err(r.error("unknown item")),
    })
}

impl Decode for Item {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        decode_item(r, 0)
    }
}

impl Encode for Store {
    fn encode(&self, w: &mut Writer) {
        text(w, &self.name);
        w.put(&self.size);
        w.put(&self.items);
    }
}

impl Decode for Store {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            name: read_text(r)?,
            size: r.get()?,
            items: decode_items(r, 0)?,
        })
    }
}
