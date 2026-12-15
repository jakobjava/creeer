//! An enclosure's exact continuation state (fire step 9): its
//! hearth (gas layers, fuel books, warm starts), the ports fixed at
//! its last rebuild, its lump centres, and — where a rebuild stated
//! wall solids — the wall island's build and unit states. Ports and
//! centres are rebuild-derived geometry, stored here only because
//! restore must not re-measure a pile that has reacted since (the
//! registry rebuild that formed this enclosure is not replayed).
//! The wall build recomputes from the same stated numbers the
//! rebuild used (ambient, pressure, contents surface from the lump
//! radii, the bed emissivity, no fixed cavity node — the registry's
//! path), so a restored island re-derives its links identically.

use super::{
    Enclosure, EnclosureRegistry, GRAVITY, PortSet, WallBuild, WallIsland, WallSolid, WallUnitState,
};
use crate::hearth::Hearth;
use crate::hearth::HearthState;
use crate::solid::SolidBody;
use creeer_materials::Material;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// The wall island's continuation state: its build inputs and every
/// unit's books (see [`WallIsland::snapshot`]).
#[derive(Clone, Debug, PartialEq)]
pub struct WallState {
    pub build: WallBuild,
    pub units: Vec<WallUnitState>,
}

/// One enclosure's exact continuation state (see the module docs).
#[derive(Clone, Debug, PartialEq)]
pub struct EnclosureState {
    pub hearth: HearthState,
    pub ports: PortSet,
    pub centres: Vec<DVec3>,
    pub ambient_k: f64,
    pub walls: Option<WallState>,
}

impl Enclosure {
    /// This enclosure's exact continuation state.
    pub fn snapshot(&self) -> EnclosureState {
        let walls = self.walls.as_ref().map(|island| {
            let contents_area: f64 = self
                .hearth
                .lumps
                .iter()
                .map(|h| 4.0 * std::f64::consts::PI * h.radius_m * h.radius_m)
                .sum();
            WallState {
                build: WallBuild {
                    ambient_k: self.ambient_k,
                    pressure_pa: self.hearth.cfg.pressure_pa,
                    gravity: GRAVITY,
                    contents_area_m2: contents_area.max(1e-9),
                    contents_emissivity: self.hearth.emissivity,
                    cavity_k: None,
                },
                units: island.snapshot(),
            }
        });
        EnclosureState {
            hearth: self.hearth.snapshot(),
            ports: self.ports,
            centres: self.centres.clone(),
            ambient_k: self.ambient_k,
            walls,
        }
    }

    /// The enclosure of `state` over `material`'s row. `wall_materials`
    /// states each wall unit's row in unit order (empty when the
    /// snapshot has no walls) — rows are pack data, never persisted.
    pub fn from_snapshot(
        state: EnclosureState,
        material: &Material,
        wall_materials: &[Material],
    ) -> Self {
        let hearth = Hearth::from_snapshot(state.hearth, material);
        let walls = state.walls.map(|ws| {
            assert_eq!(
                wall_materials.len(),
                ws.units.len(),
                "a wall snapshot needs one row per unit"
            );
            let solids: Vec<WallSolid> = ws
                .units
                .iter()
                .zip(wall_materials)
                .map(|(u, row)| {
                    let mut solid = SolidBody::from_spec(u.spec.clone());
                    solid.heat.surface_k = u.inner_k;
                    solid.heat.core_k = u.outer_k;
                    WallSolid {
                        solid,
                        material: row.clone(),
                        damage: u.refractory.base,
                    }
                })
                .collect();
            let mut island = WallIsland::new(&solids, &ws.build);
            island.restore_units(&ws.units);
            island
        });
        Self {
            hearth,
            ports: state.ports,
            centres: state.centres,
            ambient_k: state.ambient_k,
            walls,
        }
    }
}

impl EnclosureRegistry {
    /// A registry restored from one enclosure's snapshot (the
    /// save/load twin of a one-enclosure rig; see
    /// [`Enclosure::from_snapshot`]).
    pub fn restore(
        state: EnclosureState,
        material: &Material,
        wall_materials: &[Material],
    ) -> Self {
        Self::single(Enclosure::from_snapshot(state, material, wall_materials))
    }
}

fn put_build(w: &mut Writer, b: &WallBuild) {
    for v in [
        b.ambient_k,
        b.pressure_pa,
        b.gravity,
        b.contents_area_m2,
        b.contents_emissivity,
    ] {
        w.f64(v);
    }
    match b.cavity_k {
        None => w.u8(0),
        Some(t) => {
            w.u8(1);
            w.f64(t);
        }
    }
}

fn get_build(r: &mut Reader<'_>) -> Result<WallBuild, DecodeError> {
    let mut v = [0.0f64; 5];
    for slot in &mut v {
        *slot = r.finite()?;
    }
    let cavity_k = match r.u8()? {
        0 => None,
        1 => Some(r.finite()?),
        _ => return Err(r.error("unknown cavity tag")),
    };
    let ok = v[0] > 0.0
        && v[1] > 0.0
        && v[2] > 0.0
        && v[3] > 0.0
        && (0.0..=1.0).contains(&v[4])
        && cavity_k.is_none_or(|t| t > 0.0);
    if !ok {
        return Err(r.error("wall build out of range"));
    }
    Ok(WallBuild {
        ambient_k: v[0],
        pressure_pa: v[1],
        gravity: v[2],
        contents_area_m2: v[3],
        contents_emissivity: v[4],
        cavity_k,
    })
}

impl Encode for EnclosureState {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.hearth);
        w.put(&self.ports.inlet);
        w.put(&self.ports.outlet);
        w.f64(self.ports.leak_area_m2);
        w.f64(self.ports.draft_pressure_pa);
        w.f64(self.ports.vent_height_m);
        w.varint(self.centres.len() as u64);
        for c in &self.centres {
            w.put(c);
        }
        w.f64(self.ambient_k);
        match &self.walls {
            None => w.u8(0),
            Some(ws) => {
                w.u8(1);
                put_build(w, &ws.build);
                w.varint(ws.units.len() as u64);
                for u in &ws.units {
                    w.put(&u.spec);
                    w.f64(u.inner_k);
                    w.f64(u.outer_k);
                    w.put(&u.refractory);
                    w.f64(u.applied_damage);
                }
            }
        }
    }
}

impl Decode for EnclosureState {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let hearth: HearthState = r.get()?;
        let inlet = r.get()?;
        let outlet = r.get()?;
        let ports = PortSet {
            inlet,
            outlet,
            leak_area_m2: r.finite()?,
            draft_pressure_pa: r.finite()?,
            vent_height_m: r.finite()?,
        };
        if ports.leak_area_m2 < 0.0 || ports.draft_pressure_pa < 0.0 || ports.vent_height_m < 0.0 {
            return Err(r.error("port set out of range"));
        }
        let centres: Vec<DVec3> = (0..r.count(24)?)
            .map(|_| r.get())
            .collect::<Result<_, _>>()?;
        let ambient_k = r.finite()?;
        if ambient_k <= 0.0 {
            return Err(r.error("ambient out of range"));
        }
        let walls = match r.u8()? {
            0 => None,
            1 => {
                let build = get_build(r)?;
                let units: Vec<WallUnitState> = (0..r.count(64)?)
                    .map(|_| {
                        let spec = r.get()?;
                        let inner_k = r.finite()?;
                        let outer_k = r.finite()?;
                        let refractory = r.get()?;
                        let applied_damage = r.finite()?;
                        if inner_k <= 0.0
                            || outer_k <= 0.0
                            || !(0.0..=1.0).contains(&applied_damage)
                        {
                            return Err(r.error("wall unit out of range"));
                        }
                        Ok(WallUnitState {
                            spec,
                            inner_k,
                            outer_k,
                            refractory,
                            applied_damage,
                        })
                    })
                    .collect::<Result<_, _>>()?;
                if units.is_empty() {
                    return Err(r.error("a wall state needs a unit"));
                }
                Some(WallState { build, units })
            }
            _ => return Err(r.error("unknown wall tag")),
        };
        Ok(Self {
            hearth,
            ports,
            centres,
            ambient_k,
            walls,
        })
    }
}
