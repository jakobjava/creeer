//! How a heap of fuel heats a vessel by where it stands (ADR-0127): the glowing slope radiates to each
//! of its faces by how much of the heap that face sees, and a face against the coals or among them takes
//! heat through the lumps.
//!
//! - **View:** from a face's middle, the sum over patches of the slope of `cos a cos b dA / (pi r²)`
//!   (Incropera, Eq. 13.2), at most 1: a face sees no more than everything. The exchange is that of two
//!   grey surfaces ([`grey_exchange`]).
//! - **Contact:** conduction over one lump; among the lumps also their radiation to one another
//!   (Schotte 1960: `k + 4 F sigma T³ d`). Heap and charge draw level and never past it, whatever the
//!   step.
//! - **Room:** what a face does not see of the heap it sees of the room, and loses to it and to the air
//!   as a vessel lifted off the fire does ([`hot_vessel_loss_w`]).

use super::heat_live::AMBIENT_PA;
use super::hot_site::HotSite;
use super::*;
use creeer_materials::MaterialTable;
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::hearth::Cone;
use creeer_sim::items::casting::hot_vessel_loss_w;
use creeer_sim::items::{Form, Item};
use creeer_thermal::STEFAN_BOLTZMANN;
use creeer_thermal::environment::grey_exchange;
use std::f64::consts::{PI, TAU};

/// The patches the slope is seen as: rings, and sectors of each.
const RINGS: u32 = 8;
const SECTORS: u32 = 12;

/// A vessel as the heap sees it: a box, and the fuel it stands at.
#[derive(Clone, Debug)]
pub(super) struct Stand {
    /// The box's middle from the heap's (m), its half sizes and its turn.
    pub offset: DVec3,
    pub half: DVec3,
    pub turn: DQuat,
    /// Up at the heap.
    pub up: DVec3,
    /// The fuel's row and the vessel's.
    pub fuel: String,
    pub wall: String,
    /// Gravity there (m/s²).
    pub gravity: f64,
}

/// A flat bit of surface: its middle, outward normal and area (m²).
struct Face {
    at: DVec3,
    normal: DVec3,
    area_m2: f64,
}

fn box_faces(s: &Stand) -> impl Iterator<Item = Face> + '_ {
    (0..6).map(|i| {
        let (axis, side) = (i / 2, if i % 2 == 0 { -1.0 } else { 1.0 });
        let normal = s.turn * (DVec3::AXES[axis] * side);
        Face {
            at: s.offset + normal * s.half[axis],
            normal,
            area_m2: 4.0 * s.half[(axis + 1) % 3] * s.half[(axis + 2) % 3],
        }
    })
}

/// The slope of `cone` standing on `foot`.
fn slope(cone: &Cone, foot: DVec3, up: DVec3) -> Vec<Face> {
    let east = up.any_orthonormal_vector();
    let north = up.cross(east);
    let slant = (cone.radius_m * cone.radius_m + cone.height_m * cone.height_m).sqrt();
    let mut out = Vec::with_capacity((RINGS * SECTORS) as usize);
    for ring in 0..RINGS {
        let part = (f64::from(ring) + 0.5) / f64::from(RINGS);
        let radius = cone.radius_m * (1.0 - part);
        let area_m2 = TAU * radius * slant / f64::from(RINGS * SECTORS);
        for sector in 0..SECTORS {
            let angle = TAU * (f64::from(sector) + 0.5) / f64::from(SECTORS);
            let out_from = east * det::cos(angle) + north * det::sin(angle);
            out.push(Face {
                at: foot + up * (cone.height_m * part) + out_from * radius,
                normal: (out_from * cone.height_m + up * cone.radius_m) / slant,
                area_m2,
            });
        }
    }
    out
}

/// The share of all it sees that `face` sees of `patches`.
fn sees(face: &Face, patches: &[Face]) -> f64 {
    let each = patches.iter().map(|p| {
        let d = p.at - face.at;
        let (from, to) = (face.normal.dot(d), -p.normal.dot(d));
        let r2 = d.length_squared();
        if from > 0.0 && to > 0.0 {
            from * to * p.area_m2 / (PI * r2 * r2)
        } else {
            0.0
        }
    });
    each.sum::<f64>().min(1.0)
}

/// What a vessel takes from the heap now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Taken {
    /// Net radiation (W).
    pub radiation_w: f64,
    /// Conductance through the lumps at it (W/K).
    pub contact_w_k: f64,
    /// The share of its outside that is open to the room.
    pub open: f64,
}

/// What it takes and gives over a step (J).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Heating {
    /// Net radiation from the bed, and what comes through its lumps.
    pub radiation_j: f64,
    pub contact_j: f64,
    /// To the air and the room.
    pub lost_j: f64,
}

/// What the vessel at `stand` takes from `cone` of lumps `lump_m` across at `bed_k`: emissivities
/// `glow` of the fuel and `skin` of the vessel, the fuel's own conductivity `k_fuel` (W/(m K)).
fn taken(
    stand: &Stand,
    (cone, lump_m): (&Cone, f64),
    (bed_k, charge_k): (f64, f64),
    (glow, skin): (f64, f64),
    k_fuel: f64,
) -> Taken {
    let mut out = Taken::default();
    let outside: f64 = box_faces(stand).map(|f| f.area_m2).sum();
    if !(cone.radius_m > 0.0 && cone.height_m > 0.0 && lump_m > 0.0) {
        out.open = 1.0;
        return out;
    }
    // (A cone's middle is a quarter of its height up.)
    let foot = -stand.up * (0.25 * cone.height_m);
    let patches = slope(cone, foot, stand.up);
    let glowing: f64 = patches.iter().map(|p| p.area_m2).sum();
    let flux = STEFAN_BOLTZMANN * (det::pow(bed_k, 4.0) - det::pow(charge_k, 4.0));
    let between = glow / (2.0 - glow);
    let among = k_fuel + 4.0 * between * STEFAN_BOLTZMANN * bed_k * bed_k * bed_k * lump_m;
    for face in box_faces(stand) {
        let rel = face.at - foot;
        let high = rel.dot(stand.up).clamp(0.0, cone.height_m);
        let reach = (rel - stand.up * high).length();
        // How far outside the slope it is, level.
        let clear = reach - cone.radius_m * (1.0 - high / cone.height_m);
        if clear <= 0.0 {
            out.contact_w_k += face.area_m2 * among / lump_m;
            continue;
        }
        if clear <= lump_m {
            out.contact_w_k += face.area_m2 * k_fuel / lump_m;
        }
        let seen = sees(&face, &patches);
        out.open += (1.0 - seen) * face.area_m2 / outside;
        if seen > 0.0 {
            out.radiation_w += flux * grey_exchange(face.area_m2, skin, glowing, glow, seen);
        }
    }
    out
}

impl HotSite {
    /// What the charge takes from the bed and gives to the room in `dt` s, at `bed_k` and `charge_k`.
    /// With no heap, or no vessel standing by it, the bed is the closed cavity it was.
    pub(super) fn heating(
        &self,
        (bed_k, charge_k): (f64, f64),
        dt: f64,
        table: &MaterialTable,
    ) -> Heating {
        let by_heap = self.heap.as_ref().zip(self.stand.as_ref());
        let rows = |s: &Stand| table.get(&s.fuel).zip(table.get(&s.wall));
        let Some(((heap, stand), (fuel, wall))) = by_heap.and_then(|b| Some((b, rows(b.1)?)))
        else {
            let flux = det::pow(bed_k, 4.0) - det::pow(charge_k, 4.0);
            let area = self.crucible_emissivity * self.exchange_area_m2;
            return Heating {
                radiation_j: STEFAN_BOLTZMANN * area * flux * dt,
                ..Heating::default()
            };
        };
        let lumps = &self.hearth.lumps;
        let mass: f64 = lumps.iter().map(|h| h.lump.mass_kg()).sum();
        let got = taken(
            stand,
            (&heap.cone(mass), heap.lump_m),
            (bed_k, charge_k),
            (self.hearth.emissivity, self.crucible_emissivity),
            fuel.conductivity.at(bed_k),
        );
        let air_k = self.hearth.cfg.ambient_k;
        let size = stand.half * 2.0;
        let loss_w = hot_vessel_loss_w(wall, size, charge_k, air_k, AMBIENT_PA, stand.gravity);
        let bulk = self.charge.bulk();
        let bed_heat: f64 = lumps.iter().map(|h| h.lump.heat_capacity_j_k()).sum();
        let charge_heat = bulk.mass * bulk.specific_heat;
        // Implicit in both: they draw level and never past it.
        let g = got.contact_w_k * dt;
        let contact_j = if bed_heat > 0.0 && charge_heat > 0.0 {
            g * (bed_k - charge_k) / (1.0 + g * (1.0 / bed_heat + 1.0 / charge_heat))
        } else {
            0.0
        };
        Heating {
            radiation_j: got.radiation_w * dt,
            contact_j,
            lost_j: got.open * loss_w * dt,
        }
    }
}

impl ServerWorld {
    /// States for each site where its vessel stands by its heap.
    pub(super) fn stand_vessels(&mut self) {
        for k in 0..self.hot.entries.len() {
            let stand = self.stand_of(k);
            self.hot.entries[k].site.stand = stand;
        }
    }

    fn stand_of(&self, k: usize) -> Option<Stand> {
        let entry = &self.hot.entries[k];
        let vessel = entry.crucible?;
        let ((at, turn), (bed, _)) = (self.pose(vessel)?, self.pose(entry.bed)?);
        let Item::Piece(piece, _) = self.items.bodies.get(&vessel)? else {
            return None;
        };
        let Form::Block { size } = piece.form else {
            return None;
        };
        Some(Stand {
            offset: at - bed,
            half: size * 0.5,
            turn,
            up: bed.normalize(),
            fuel: entry.bed_row.clone(),
            wall: piece.material.clone(),
            gravity: (self.world.planet.as_ref())
                .map_or(9.806_65, |p| p.acceleration(bed).length()),
        })
    }
}

#[cfg(test)]
#[path = "hot_site_view_tests.rs"]
mod tests;
