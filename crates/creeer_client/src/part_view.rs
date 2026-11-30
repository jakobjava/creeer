//! Things drawn as what they are (G2.11, ADR-0041): a rod round in its wood, a board sawn, a
//! stone a speckled lump in its rock's colour, a made tool its haft and head, a dead branch with
//! its bark. The drawn shape is the simulated one (`art-style.md` §2): a rod's hull is its
//! sixteen-sided prism (`creeer_server`'s `item_bodies.rs`), drawn as the round it stands for;
//! a stone's an ellipsoid. What a thing is made of shows by its token (`part_meshes.rs`).

use crate::part_meshes::PartMeshes;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_render::{Instance, Material, MeshId, Scene};

/// A thing's shape, in its own frame: a rod along its x axis (its top `taper` times as thick as
/// its bottom), a block of these half extents, a lump (an ellipsoid) of these half axes, or a
/// piece told only by its box (a made thing's, a thing laid: by its material, see [`piece`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Rod {
        radius: f64,
        length: f64,
        taper: f64,
    },
    Block(DVec3),
    Lump(DVec3),
    Piece(DVec3),
}

/// What a thing is made of, as drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// A material or a rock by its colour (an item's: `Matter::colour`).
    Colour([u8; 3]),
    /// A log of species `k` (bark, cut ends).
    Log(u16),
    /// Dead wood lying about.
    Deadwood,
    /// A built structure's piece broken free (`part_fit.rs`): the frame tells no member's wood,
    /// and every part G2 builds with is wood (`creeer_server`'s `building_parts.rs`), so
    /// `timber` (ADR-0041, Limits).
    Built,
    /// A built structure's member, as [`Made::Built`]: the stress overlay draws it itself.
    Member,
}

/// A thing to draw: where, turned how, its form, what it is made of, a key that makes it its
/// own (its tone and grain), its age (years weathered, wear), and its mass if known (kg, 0
/// unknown: a block's tells whether it is hollow, `PartMeshes::hollow`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thing {
    pub centre: DVec3,
    pub turn: DQuat,
    pub form: Form,
    pub made: Made,
    pub key: u64,
    pub age: (f32, f32),
    pub mass: f64,
}

/// How a rod's hull is told (a prism along x: both its ends' rings of one radius), if it is one:
/// its radius and length.
pub fn rod_of(corners: &[DVec3]) -> Option<(f64, f64)> {
    use creeer_math::det::hypot;
    let half = corners.iter().map(|c| c.x.abs()).fold(0.0, f64::max);
    let radius = (corners.iter())
        .map(|c| hypot(c.y, c.z))
        .fold(0.0, f64::max);
    let all = corners.len() >= 12
        && corners.iter().all(|c| {
            (c.x.abs() - half).abs() <= 1e-3 * half
                && (hypot(c.y, c.z) - radius).abs() <= 1e-3 * radius
        });
    (all && half > 0.0 && radius > 0.0).then_some((radius, 2.0 * half))
}

/// An item body of hull `corners` (about its centre `p`, turned by `q`) and `colour`, with the
/// pieces it is made of if any (each at, turned, half extents, colour, about its centre), as the
/// things it is drawn as.
pub fn item(
    out: &mut Vec<Thing>,
    (p, q): (DVec3, DQuat),
    corners: &[DVec3],
    colour: [u8; 3],
    pieces: &[creeer_net::message::Part],
    key: u32,
) {
    let key = u64::from(key);
    if !pieces.is_empty() {
        for (k, part) in pieces.iter().enumerate() {
            out.push(Thing {
                centre: p + q * part.at,
                turn: q * part.turn,
                form: Form::Piece(part.half),
                made: Made::Colour(part.colour),
                key: key.wrapping_mul(31).wrapping_add(k as u64),
                age: (0.0, 0.0),
                mass: 0.0,
            });
        }
        return;
    }
    let (lo, hi) =
        (corners.iter()).fold((DVec3::MAX, DVec3::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let form = match rod_of(corners) {
        Some((radius, length)) => Form::Rod {
            radius,
            length,
            taper: 1.0,
        },
        None => Form::Lump((hi - lo) * 0.5),
    };
    out.push(Thing {
        centre: p + q * ((lo + hi) * 0.5),
        turn: q,
        form,
        made: Made::Colour(colour),
        key,
        age: (0.0, 0.0),
        mass: 0.0,
    });
}

/// An item body that is a block of `half` extents of the material coloured `colour` (a sill, a
/// crate, a strip, a granite block, a sack of gravel), about `p` turned by `q`, `age` weathered,
/// of `mass` (kg).
pub fn block(
    key: u32,
    (p, q): (DVec3, DQuat),
    half: DVec3,
    colour: [u8; 3],
    (age, mass): ((f32, f32), f64),
) -> Thing {
    Thing {
        centre: p,
        turn: q,
        form: Form::Block(half),
        made: Made::Colour(colour),
        key: u64::from(key),
        age,
        mass,
    }
}

/// Member `k` of built structure `key` from `a` to `b` (world), of `radius`, as a round part.
pub fn member(key: u32, k: usize, (a, b): (DVec3, DVec3), radius: f64) -> Option<Thing> {
    let along = b - a;
    let length = along.length();
    (length > 1e-6).then(|| Thing {
        centre: 0.5 * (a + b),
        turn: DQuat::from_rotation_arc(DVec3::X, along / length),
        form: Form::Rod {
            radius,
            length,
            taper: 1.0,
        },
        made: Made::Member,
        key: u64::from(key) << 16 | (k as u64 & 0xffff),
        age: (0.0, 0.0),
        mass: 0.0,
    })
}

/// A piece of a made thing (or a thing laid) by its box and whether it is `wooden`: wood with a
/// round section is a rod (a haft, a stick: items are made as rods, never square), other wood a
/// block (a strip), anything else a lump (a stone).
pub fn piece(half: DVec3, wooden: bool) -> Form {
    if wooden && (half.y - half.z).abs() <= 1e-3 * half.y.max(half.z) && half.x > half.y {
        Form::Rod {
            radius: half.y,
            length: 2.0 * half.x,
            taper: 1.0,
        }
    } else if wooden {
        Form::Block(half)
    } else {
        Form::Lump(half)
    }
}

/// A key's tone and seed (0–1 each): no two parts alike (`art-style.md` §6, layer 1).
fn tone_seed(key: u64) -> (f32, f32) {
    let h = key
        .wrapping_add(0x9e37_79b9_7f4a_7c15)
        .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let h = (h ^ (h >> 31)).wrapping_mul(0x94d0_49bb_1331_11eb);
    #[allow(clippy::cast_precision_loss)] // 24 bits each
    let unit = |s: u32| ((h >> s) & 0xff_ffff) as f32 / 16_777_215.0;
    (unit(0), unit(24))
}

/// The mesh, frame and scale `thing` is drawn with, if `meshes` has one for it.
pub fn placed(thing: &Thing, meshes: &PartMeshes) -> Option<(MeshId, Frame64, Vec3, f32)> {
    // The unit cylinder stands along Y; a rod lies along its frame's x.
    let lying = DQuat::from_rotation_z(-std::f64::consts::FRAC_PI_2);
    let form = match (thing.form, thing.made) {
        (Form::Piece(half), Made::Colour(c)) => piece(half, meshes.round_of(c).is_some()),
        (Form::Piece(half), _) => Form::Lump(half),
        (form, _) => form,
    };
    // A block of rock: dressed stone if solid, a sack if loose ground (it keeps no block's shape
    // without one); both in their own colour with their pattern (G2.11 L2).
    if let (Form::Block(half), Made::Colour(c)) = (form, thing.made)
        && meshes.rock(c).is_some()
    {
        return Some((
            meshes.block_of(c)?,
            Frame64::new(thing.centre, thing.turn),
            (half * 2.0).as_vec3(),
            1.0,
        ));
    }
    #[allow(clippy::cast_possible_truncation)] // render-space sizes
    match (form, thing.made) {
        (
            Form::Rod {
                radius,
                length,
                taper,
            },
            made,
        ) => {
            let mesh = match made {
                Made::Colour(c) => meshes.round_of(c)?,
                Made::Log(k) => meshes.log(usize::from(k))?,
                Made::Deadwood => meshes.deadwood?,
                Made::Built | Made::Member => meshes.built?,
            };
            let d = (2.0 * radius) as f32;
            Some((
                mesh,
                Frame64::new(thing.centre, thing.turn * lying),
                Vec3::new(d, length as f32, d),
                taper as f32,
            ))
        }
        (Form::Block(half), made @ (Made::Colour(_) | Made::Built | Made::Member)) => Some((
            match made {
                Made::Colour(c) => meshes.board_of(c)?,
                _ => meshes.built_board?,
            },
            Frame64::new(thing.centre, thing.turn),
            (half * 2.0).as_vec3(),
            1.0,
        )),
        (Form::Lump(half), made) => Some((
            match made {
                Made::Colour(c) => meshes.lump_of(c)?,
                _ => meshes.stone?,
            },
            Frame64::new(thing.centre, thing.turn),
            (half * 2.0).as_vec3(),
            1.0,
        )),
        _ => None,
    }
}

/// Draws `things` at `origin` into `scene`. Returns what has no mesh of its own (a rod or block
/// of a material that is not wood), for the caller to draw plainly.
pub fn draw(scene: &mut Scene, meshes: &PartMeshes, origin: DVec3, things: &[Thing]) -> Vec<Thing> {
    let mut rest = Vec::new();
    let mut boards = Vec::new();
    for thing in things {
        // A hollow wooden block is a crate: drawn as its boards (`part_crate.rs`).
        if let (Form::Block(half), Made::Colour(c)) = (thing.form, thing.made)
            && meshes.board_of(c).is_some()
            && meshes.hollow(half, thing.mass)
        {
            boards.clear();
            crate::part_crate::boards(thing, half, &mut boards);
            rest.extend(draw(scene, meshes, origin, &boards));
            continue;
        }
        let Some((mesh, frame, scale, taper)) = placed(thing, meshes) else {
            rest.push(*thing);
            continue;
        };
        let material = if meshes.plain(mesh) {
            let Made::Colour(rock) = thing.made else {
                rest.push(*thing);
                continue;
            };
            // A stone or a block in its rock's colour; a sack in its cloth's. Each its own tone,
            // ±10 % (`art-style.md` §6, layer 1: no two alike).
            let colour = if Some(mesh) == meshes.sack {
                meshes.cloth
            } else {
                rock
            };
            let tone = 0.9 + 0.2 * tone_seed(thing.key).0;
            Material::dielectric(colour.map(|c| f32::from(c) / 255.0 * tone), 0.9)
        } else {
            let (tone, seed) = tone_seed(thing.key);
            Material::part(tone, seed, taper)
        };
        // Trees and dead wood are an overlay's surroundings, left as they are; parts and items
        // without data recede (`art-style.md` §3.7; G2.11 L2).
        let heat = matches!(thing.made, Made::Log(_) | Made::Deadwood)
            .then_some(creeer_render::SURROUNDINGS);
        scene.add(
            mesh,
            Instance {
                frame: Frame64::new(origin + frame.position, frame.rotation),
                scale,
                material: material.aged(thing.age.0, thing.age.1),
                heat,
            },
        );
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bridge site's loads (`data/kit.ron`) drawn as what they are (G2.11 L2): a granite
    /// block dressed stone with its crystals, a sack of gravel a sack in its cloth's colour, the
    /// load crate its boards, a sleeper a sawn block; none plainly.
    #[test]
    fn the_loads_are_drawn_as_what_they_are() {
        let data = creeer_data::Data::base();
        let palette = creeer_art::Palette::from_data(&data).expect("the palette");
        let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&data).expect("rocks");
        let materials = creeer_materials::MaterialTable::from_data(&data).expect("materials");
        let mut arena = creeer_render::MeshArena::default();
        let meshes =
            PartMeshes::register(&mut arena, &palette, &[]).with_matter(&rocks, &materials);
        let colour = |name| rocks.rocks[usize::from(rocks.rock(name).expect(name))].color;
        let timber = (palette.token("timber").and_then(|t| t.shade.fixed()))
            .expect("timber")
            .0;
        let at = (DVec3::ZERO, DQuat::IDENTITY);
        let crate_half = DVec3::new(0.4, 0.25, 0.25);
        let things = [
            block(
                1,
                at,
                DVec3::new(0.16, 0.075, 0.1),
                colour("granite"),
                ((0.0, 0.0), 25.5),
            ),
            block(
                2,
                at,
                DVec3::new(0.225, 0.05, 0.145),
                colour("gravel"),
                ((0.0, 0.0), 25.0),
            ),
            block(3, at, crate_half, timber, ((0.0, 0.0), 18.0)),
            block(
                4,
                at,
                DVec3::new(0.6, 0.05, 0.075),
                timber,
                ((0.0, 0.0), 7.56),
            ),
        ];
        let mut scene = Scene::default();
        let rest = draw(&mut scene, &meshes, DVec3::ZERO, &things);
        assert!(rest.is_empty(), "drawn plainly: {rest:?}");
        let count = |mesh: Option<MeshId>| mesh.map_or(0, |m| scene.instances_of(m).len());
        assert_eq!(count(meshes.block_of(colour("granite"))), 1);
        assert_eq!(
            meshes.dressed.map(|d| d[1]),
            meshes.block_of(colour("granite"))
        );
        let sack = scene.instances_of(meshes.sack.expect("a sack"));
        assert_eq!(sack.len(), 1);
        // In its cloth's colour, in a tone of its own.
        let cloth = meshes.cloth.map(|c| f32::from(c) / 255.0);
        let tone = sack[0].material.base_color[0] / cloth[0];
        assert!((0.9..=1.1).contains(&tone), "{tone}");
        assert!((0..3).all(|k| (sack[0].material.base_color[k] - cloth[k] * tone).abs() < 1e-6));
        // The crate's boards and the solid block, all sawn timber.
        assert!(
            count(meshes.board_of(timber)) > 16,
            "{}",
            count(meshes.board_of(timber))
        );
    }

    /// A rod's prism is told from a stone's ellipsoid; tones differ from part to part.
    #[test]
    fn a_rod_s_hull_is_told_by_its_rings() {
        use creeer_math::det::sin_cos;
        let prism: Vec<DVec3> = (0..32)
            .map(|k| {
                let (s, c) = sin_cos(f64::from(k % 16) * std::f64::consts::TAU / 16.0);
                let x = if k < 16 { -0.8 } else { 0.8 };
                DVec3::new(x, 0.05 * c, 0.05 * s)
            })
            .collect();
        let (radius, length) = rod_of(&prism).expect("a rod");
        assert!((radius - 0.05).abs() < 1e-9 && (length - 1.6).abs() < 1e-9);
        let lump: Vec<DVec3> = (0..62)
            .map(|k| {
                let (s, c) = sin_cos(f64::from(k) * 0.7);
                let (s3, _) = sin_cos(f64::from(k) * 0.21);
                DVec3::new(0.1 * c, 0.05 * s, 0.08 * s3)
            })
            .collect();
        assert!(rod_of(&lump).is_none());
        let tones: Vec<f32> = (0..50).map(|k| tone_seed(k).0).collect();
        let mean = tones.iter().sum::<f32>() / 50.0;
        assert!((0.35..0.65).contains(&mean), "{mean}");
        assert!(tones.iter().all(|t| (0.0..=1.0).contains(t)));
        assert_ne!(tone_seed(1), tone_seed(2));
    }
}
