//! A workbench as nailed timbers (G3.1 phase 2 step 3, research §1.5/§3.4):
//! the shared dimensions every other piece of the bench slice reads — the
//! starter folio (`draft_starters.rs`), the creative/test staging that
//! assembles a bench in the world (`creeer_server::play::cog`), and the
//! holding tests. The bench is ordinary parts fastened with ordinary
//! fasteners (`data/fasteners.ron`): nothing here is a bench mode, and the
//! top is recognised from its cells by test/view code, never by a
//! dimension check in the simulation (the bench-view branch owns that).
//!
//! Local frame: origin at the ground under the bench's middle, `+x` along
//! its length (east, 1.30 m), `+y` up, `+z` across its width (north,
//! 0.56 m). The top is ten parallel slabs running across the width, each
//! 110 mm wide with a 22 mm dog-hole gap to the next — a gap a 19 mm
//! holdfast shank fits, angled, and wedges in (research §1.5). The top
//! surface stands 0.90 m over the ground.

use crate::assembly::{Fastening, Motion, Part, Profile};
use crate::draft::{Folio, PlannedMember, Sheet, SheetPlane};
use crate::fasteners::{Fastener, side};
use creeer_materials::MaterialTable;
use creeer_math::glam::DVec3;
use creeer_physics::structure::Material;

/// The bench top surface over the ground (m): a standing worker's
/// waist-high bench (research §1.5's 0.90 m), ±5 mm by the contract.
pub const TOP_HEIGHT: f64 = 0.90;
/// The top's length (m, along `+x`).
pub const TOP_LENGTH: f64 = 1.30;
/// The top's width (m, along `+z`).
pub const TOP_WIDTH: f64 = 0.56;
/// Top slabs across the length.
pub const TOP_SLABS: usize = 10;
/// One top slab's width (m, along `+x`).
pub const SLAB_WIDTH: f64 = 0.11;
/// The gap between top slabs (m): the dog holes. A 19 mm holdfast shank
/// fits a 22 mm gap upright and wedges in it angled 10–15° (research §1.5).
pub const DOG_GAP: f64 = 0.022;
/// A top slab's thickness (m, vertical).
pub const SLAB_THICKNESS: f64 = 0.055;
/// The bearers under the top, their centres across the width (m, `±z`).
pub const BEARER_Z: f64 = 0.17;
/// A bearer's section: height (m, vertical) by depth (m, across).
pub const BEARER_HEIGHT: f64 = 0.09;
pub const BEARER_DEPTH: f64 = 0.045;
/// The bearers' length (m, along `+x`), inset from the top's ends.
pub const BEARER_LENGTH: f64 = 1.14;
/// The legs' centres along the length (m, `±x`) and across (`±z`).
pub const LEG_X: f64 = 0.52;
pub const LEG_Z: f64 = 0.17;
/// A leg's section (m by m): square, grain vertical. Chunky legs are most
/// of the bench's weight: a light bench tips south before its hook slips
/// (measured, ADR-00XX), and 150 mm legs put ~50 kg under the top.
pub const LEG_SECTION: f64 = 0.15;
/// The side stretchers between leg pairs: their height over the ground
/// (m), section height by depth (m).
pub const STRETCHER_Y: f64 = 0.18;
pub const STRETCHER_HEIGHT: f64 = 0.09;
pub const STRETCHER_DEPTH: f64 = 0.04;
/// The bench-hook batten on the top's front (`-z`) edge: its length (m,
/// along `+x`, centred), its height over the top (m) and its width across
/// (m). Work pushed toward the front bears on it (research §1.5).
pub const HOOK_LENGTH: f64 = 0.45;
pub const HOOK_HEIGHT: f64 = 0.02;
pub const HOOK_WIDTH: f64 = 0.025;

/// Part indices in [`parts`]/[`fastenings`], in the order built.
pub const BEARER_SOUTH: usize = TOP_SLABS;
pub const BEARER_NORTH: usize = TOP_SLABS + 1;
pub const LEG_SOUTH_WEST: usize = TOP_SLABS + 2;
pub const LEG_NORTH_WEST: usize = TOP_SLABS + 3;
pub const LEG_SOUTH_EAST: usize = TOP_SLABS + 4;
pub const LEG_NORTH_EAST: usize = TOP_SLABS + 5;
pub const STRETCHER_SOUTH: usize = TOP_SLABS + 6;
pub const STRETCHER_NORTH: usize = TOP_SLABS + 7;
pub const HOOK: usize = TOP_SLABS + 8;

/// A top slab's centre along `+x` (m), for slab `i` (`0..TOP_SLABS`).
pub fn slab_centre_x(i: usize) -> f64 {
    #[allow(clippy::cast_precision_loss)] // ten slabs
    let i = i as f64;
    -0.5 * TOP_LENGTH + SLAB_WIDTH * 0.5 + i * (SLAB_WIDTH + DOG_GAP)
}

/// The bearers' top (m): underside of the top slabs.
fn bearer_top() -> f64 {
    TOP_HEIGHT - SLAB_THICKNESS
}

/// A leg's length (m): ground to the bearer's underside.
fn leg_length() -> f64 {
    bearer_top() - BEARER_HEIGHT
}

/// One member's layout in the bench's local frame (the single geometry
/// `parts()` and `folio()` both derive from — LAWS 12, review #1).
struct Layout {
    start: DVec3,
    end: DVec3,
    up: DVec3,
    width: f64,
    depth: f64,
}

fn layout() -> Vec<Layout> {
    let top_y = TOP_HEIGHT - 0.5 * SLAB_THICKNESS;
    let half_w = 0.5 * TOP_WIDTH;
    let board = |start: DVec3, end: DVec3, up: DVec3, width: f64, depth: f64| Layout {
        start,
        end,
        up,
        width,
        depth,
    };
    let mut out = Vec::with_capacity(TOP_SLABS + 9);
    for i in 0..TOP_SLABS {
        let x = slab_centre_x(i);
        out.push(board(
            DVec3::new(x, top_y, -half_w),
            DVec3::new(x, top_y, half_w),
            DVec3::X,
            SLAB_WIDTH,
            SLAB_THICKNESS,
        ));
    }
    for z in [-BEARER_Z, BEARER_Z] {
        let half = 0.5 * BEARER_LENGTH;
        out.push(board(
            DVec3::new(-half, bearer_top() - 0.5 * BEARER_HEIGHT, z),
            DVec3::new(half, bearer_top() - 0.5 * BEARER_HEIGHT, z),
            DVec3::Y,
            BEARER_HEIGHT,
            BEARER_DEPTH,
        ));
    }
    for (x, z) in [
        (-LEG_X, -LEG_Z),
        (-LEG_X, LEG_Z),
        (LEG_X, -LEG_Z),
        (LEG_X, LEG_Z),
    ] {
        out.push(board(
            DVec3::new(x, 0.0, z),
            DVec3::new(x, leg_length(), z),
            DVec3::X,
            LEG_SECTION,
            LEG_SECTION,
        ));
    }
    for z in [-LEG_Z, LEG_Z] {
        // Ends at the legs' inner faces: the stretcher tenons between them.
        let end = LEG_X - 0.5 * LEG_SECTION;
        out.push(board(
            DVec3::new(-end, STRETCHER_Y, z),
            DVec3::new(end, STRETCHER_Y, z),
            DVec3::Y,
            STRETCHER_HEIGHT,
            STRETCHER_DEPTH,
        ));
    }
    let hook_z = -half_w + 0.5 * HOOK_WIDTH;
    let half_hook = 0.5 * HOOK_LENGTH;
    out.push(board(
        DVec3::new(-half_hook, TOP_HEIGHT + 0.5 * HOOK_HEIGHT, hook_z),
        DVec3::new(half_hook, TOP_HEIGHT + 0.5 * HOOK_HEIGHT, hook_z),
        DVec3::Z,
        HOOK_WIDTH,
        HOOK_HEIGHT,
    ));
    out
}

/// The bench's parts in the local frame, of `material` (seasoned spruce
/// C24 from the packs' structural data, never a constant here: the caller
/// reads it from the material table, LAWS 2).
pub fn parts(material: Material) -> Vec<Part> {
    layout()
        .into_iter()
        .map(|p| Part {
            start: p.start,
            end: p.end,
            up: p.up,
            profile: Profile::Board {
                width: p.width,
                depth: p.depth,
            },
            material,
            motion: Motion::default(),
        })
        .collect()
}

/// The joint law of one `fastener` through part `a` (thickness `ta` m along
/// it, its head side) into part `b` (`tb` m), their axes `between` (m)
/// apart, in spruce: the server's own placement (one fastener, bearing over
/// the narrower member's thickness squared, `building_parts.rs`).
fn law(
    materials: &MaterialTable,
    fastener: &Fastener,
    wood: &str,
    (ta, tb, between): (f64, f64, f64),
) -> Result<creeer_physics::structure::JointLaw, String> {
    let m = materials
        .get(wood)
        .ok_or_else(|| format!("no material {wood}"))?;
    let at = crate::law::Placement {
        count: 1,
        spread: 0.0,
        contact: ta.min(tb) * ta.min(tb),
    };
    fastener.law(materials, (&side(m, ta)?, &side(m, tb)?), &at, between)
}

/// The bench's fastenings: top slabs nailed down to both bearers
/// (`nails`, through the slab into the bearer), bearers pegged to the legs
/// (`pegs`, through the bearer's side into the leg), stretchers pegged to
/// the legs, and the hook batten nailed through into the top slabs
/// (`hook_nails`). Thicknesses are each member's least section dimension
/// along the fastener, as the server's `joint_law` takes them from a
/// member (`member()` in `creeer_physics::structure`): the bearer enters
/// a slab nail with its depth, not its height.
pub fn fastenings(
    materials: &MaterialTable,
    wood: &str,
    nails: &Fastener,
    pegs: &Fastener,
    hook_nails: &Fastener,
) -> Result<Vec<Fastening>, String> {
    let slab_axes = 0.5 * (SLAB_THICKNESS + BEARER_HEIGHT);
    let slab_bearer = law(
        materials,
        nails,
        wood,
        (SLAB_THICKNESS, BEARER_DEPTH, slab_axes),
    )?;
    let bearer_leg_axes = 0.5 * BEARER_HEIGHT;
    let bearer_leg = law(
        materials,
        pegs,
        wood,
        (BEARER_DEPTH, LEG_SECTION, bearer_leg_axes),
    )?;
    let leg_stretcher_axes = 0.5 * LEG_SECTION;
    let leg_stretcher = law(
        materials,
        pegs,
        wood,
        (LEG_SECTION, STRETCHER_DEPTH, leg_stretcher_axes),
    )?;
    let hook_axes = 0.5 * (HOOK_HEIGHT + SLAB_THICKNESS);
    let hook_slab = law(
        materials,
        hook_nails,
        wood,
        (HOOK_WIDTH.min(HOOK_HEIGHT), SLAB_THICKNESS, hook_axes),
    )?;
    let bearer_mid = 0.5 * BEARER_LENGTH;
    let mut out = Vec::new();
    for i in 0..TOP_SLABS {
        let x = slab_centre_x(i);
        for (bearer, z) in [(BEARER_SOUTH, -BEARER_Z), (BEARER_NORTH, BEARER_Z)] {
            out.push(Fastening {
                a: i,
                b: bearer,
                on_a: z + 0.5 * TOP_WIDTH,
                // The end slabs' centres fall just past the bearer's ends
                // (the bearer is inset from the top's ends): their nail
                // lands at the bearer's end, as `node_at` finds it.
                on_b: (x + bearer_mid).clamp(0.0, BEARER_LENGTH),
                law: slab_bearer,
            });
        }
    }
    // In leg order (south-west, north-west, south-east, north-east): the
    // order a bench is framed up in, and the order staging merges them.
    for (leg, bearer) in [
        (LEG_SOUTH_WEST, BEARER_SOUTH),
        (LEG_NORTH_WEST, BEARER_NORTH),
        (LEG_SOUTH_EAST, BEARER_SOUTH),
        (LEG_NORTH_EAST, BEARER_NORTH),
    ] {
        let x = if leg == LEG_SOUTH_WEST || leg == LEG_NORTH_WEST {
            -LEG_X
        } else {
            LEG_X
        };
        out.push(Fastening {
            a: bearer,
            b: leg,
            on_a: x + bearer_mid,
            on_b: leg_length(),
            law: bearer_leg,
        });
    }
    for (stretcher, legs) in [
        (STRETCHER_SOUTH, [LEG_SOUTH_WEST, LEG_SOUTH_EAST]),
        (STRETCHER_NORTH, [LEG_NORTH_WEST, LEG_NORTH_EAST]),
    ] {
        for (k, leg) in legs.iter().enumerate() {
            let on_b = if k == 0 {
                0.0
            } else {
                2.0 * (LEG_X - 0.5 * LEG_SECTION)
            };
            out.push(Fastening {
                a: *leg,
                b: stretcher,
                on_a: STRETCHER_Y,
                on_b,
                law: leg_stretcher,
            });
        }
    }
    for i in [4usize, 5] {
        out.push(Fastening {
            a: HOOK,
            b: i,
            on_a: slab_centre_x(i) + 0.5 * HOOK_LENGTH,
            on_b: -0.5 * TOP_WIDTH + 0.5 * HOOK_WIDTH + 0.5 * TOP_WIDTH,
            law: hook_slab,
        });
    }
    Ok(out)
}

/// A part's kit name, by its index in [`layout`].
fn part_name(i: usize) -> &'static str {
    match i {
        i if i < TOP_SLABS => "bench top slab",
        BEARER_SOUTH | BEARER_NORTH => "bench bearer",
        LEG_SOUTH_WEST..=LEG_NORTH_EAST => "bench leg",
        STRETCHER_SOUTH | STRETCHER_NORTH => "bench stretcher",
        _ => "bench hook batten",
    }
}

/// The starter folio for the bench (`draft_starters.rs`): a top plan with
/// the slabs and hook batten, a side elevation with bearers, legs and
/// stretchers, and the two end elevations — every member derived from
/// [`layout`], the same geometry `parts()` builds. Part names are the
/// kit's (`data/kit.ron`), so a player builds it from kit timbers by hand.
pub fn folio() -> Folio {
    let layout = layout();
    let member = |p: &Layout, xy: fn(DVec3) -> [f64; 2], name: &str| PlannedMember {
        start: xy(p.start),
        end: xy(p.end),
        width: p.width,
        thickness: p.depth,
        part_name: Some(name.to_owned()),
        on_edge: false,
    };
    let mut top = Sheet::new("Top Plan", SheetPlane::Top, layout[0].start.y);
    for (i, p) in layout.iter().enumerate() {
        if i < TOP_SLABS || i == HOOK {
            top.members.push(member(p, |v| [v.x, v.z], part_name(i)));
        }
    }
    let side = |name: &str, z_off: f64| {
        let mut s = Sheet::new(name, SheetPlane::Side, z_off);
        for (i, p) in layout.iter().enumerate() {
            if (p.start.z - z_off).abs() < 1e-9 && i >= BEARER_SOUTH && i != HOOK {
                s.members.push(member(p, |v| [v.x, v.y], part_name(i)));
            }
        }
        s
    };
    let end = |name: &str, x_off: f64| {
        let mut s = Sheet::new(name, SheetPlane::Front, x_off);
        for (i, p) in layout.iter().enumerate() {
            if (p.start.x - x_off).abs() < 1e-9 && p.start.y.abs() < 1e-9 {
                s.members.push(member(p, |v| [v.z, v.y], part_name(i)));
            }
        }
        s
    };
    Folio {
        name: "Workbench".into(),
        sheets: vec![
            side("Front Side", -BEARER_Z),
            side("Back Side", BEARER_Z),
            end("Left End", -LEG_X),
            end("Right End", LEG_X),
            top,
        ],
    }
}
