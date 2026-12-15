//! The device catalogue: the shipped diode, battery, solar-module, machine,
//! electrolyzer and induction-motor rows from pack data (`data/electric/devices.ron`),
//! loaded once at startup. The device equations are in [`crate::devices`],
//! [`crate::cell`] and [`crate::induction`]; this module only states their numbers.

use crate::cell::{Electrolyzer, ElectrolyzerDef};
use crate::devices::{Battery, DcMachine, Diode, SolarModule};
use crate::induction::{InductionMotor, InductionMotorDef};
use creeer_materials::Curve;
use serde::Deserialize;
use std::sync::Arc;

/// The device catalogue: named diode, battery, solar-module and machine rows, from pack
/// data. The shipped rows are compiled in (the `MaterialTable::reference()` pattern, so
/// no crate dependency is forced); loading them at startup steps nothing per tick — the
/// stepping arithmetic reads the same fields it always did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceTable {
    diodes: Vec<(String, Diode)>,
    batteries: Vec<(String, Battery)>,
    solar_modules: Vec<(String, SolarModule)>,
    machines: Vec<(String, DcMachine)>,
    electrolyzers: Vec<(String, Electrolyzer)>,
    induction_motors: Vec<(String, InductionMotor)>,
}

/// The shipped catalogue (`data/electric/devices.ron`), compiled in for tests and benches.
const REFERENCE: &str = include_str!("../../../data/electric/devices.ron");

/// One row of the catalogue file, per device kind. Bare SI floats throughout (the
/// `tools.ron` precedent); every field is required, so a missing field is a load error.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DevicesDef {
    diodes: Vec<DiodeDef>,
    batteries: Vec<BatteryDef>,
    solar_modules: Vec<SolarDef>,
    machines: Vec<MachineDef>,
    electrolyzers: Vec<ElectrolyzerDef>,
    induction_motors: Vec<InductionMotorDef>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DiodeDef {
    name: String,
    saturation: f64,
    emission: f64,
    series: f64,
    light: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BatteryDef {
    name: String,
    ocv: Vec<(f64, f64)>,
    capacity: f64,
    r0: f64,
    r1: f64,
    c1: f64,
    available: f64,
    rate: f64,
    cutoff: f64,
    reconnect: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SolarDef {
    name: String,
    cells: f64,
    short_circuit: f64,
    open_circuit: f64,
    current_coefficient: f64,
    voltage_coefficient: f64,
    ideality: f64,
    series: f64,
    parallel: f64,
    area: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MachineDef {
    name: String,
    constant: f64,
    resistance: f64,
    inductance: f64,
    inertia: f64,
    friction: f64,
}

/// Every value finite, and `name` not empty.
fn head(kind: &str, name: &str, values: &[f64]) -> Result<(), String> {
    if name.is_empty() {
        return Err(format!("devices: a {kind} row has no name"));
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(format!("devices: {kind} {name:?} has a non-finite number"));
    }
    Ok(())
}

impl DiodeDef {
    fn build(&self) -> Result<Diode, String> {
        head(
            "diode",
            &self.name,
            &[self.saturation, self.emission, self.series, self.light],
        )?;
        if self.saturation <= 0.0 || self.emission <= 0.0 || self.series < 0.0 {
            return Err(format!(
                "devices: diode {:?} needs I_s > 0, n > 0, R_s >= 0",
                self.name
            ));
        }
        if !(0.0..=1.0).contains(&self.light) {
            return Err(format!(
                "devices: diode {:?} light share {} is outside 0–1",
                self.name, self.light
            ));
        }
        Ok(Diode {
            saturation: self.saturation,
            emission: self.emission,
            series: self.series,
            light: self.light,
        })
    }
}

impl BatteryDef {
    fn build(&self) -> Result<Battery, String> {
        head(
            "battery",
            &self.name,
            &[
                self.capacity,
                self.r0,
                self.r1,
                self.c1,
                self.available,
                self.rate,
                self.cutoff,
                self.reconnect,
            ],
        )?;
        if self.capacity <= 0.0
            || self.r0 < 0.0
            || self.r1 < 0.0
            || self.c1 < 0.0
            || self.rate <= 0.0
            || self.cutoff <= 0.0
            || self.reconnect < 0.0
        {
            // k = 0 divides by the well rate in the stepper (μ/λ): a catalogue row must
            // state a diffusion rate (audit M3). A hand-built `Battery` with k = 0 still
            // steps finite via the no-diffusion limit in `finish::wells`.
            return Err(format!(
                "devices: battery {:?} needs capacity > 0, k > 0, R/C >= 0, cutoff > 0, \
                 reconnect >= 0 V",
                self.name
            ));
        }
        if self.available <= 0.0 || self.available > 1.0 {
            return Err(format!(
                "devices: battery {:?} available share {} is outside (0, 1]",
                self.name, self.available
            ));
        }
        let ocv = Curve::new(self.ocv.clone())
            .map_err(|e| format!("devices: battery {:?}: {e}", self.name))?;
        Ok(Battery {
            ocv: Arc::new(ocv),
            capacity: self.capacity,
            r0: self.r0,
            r1: self.r1,
            c1: self.c1,
            available: self.available,
            rate: self.rate,
            cutoff: self.cutoff,
            reconnect: self.reconnect,
        })
    }
}

impl SolarDef {
    fn build(&self) -> Result<SolarModule, String> {
        head(
            "solar module",
            &self.name,
            &[
                self.cells,
                self.short_circuit,
                self.open_circuit,
                self.current_coefficient,
                self.voltage_coefficient,
                self.ideality,
                self.series,
                self.parallel,
                self.area,
            ],
        )?;
        if self.cells <= 0.0
            || self.short_circuit <= 0.0
            || self.open_circuit <= 0.0
            || self.ideality <= 0.0
            || self.series <= 0.0
            || self.parallel <= 0.0
            || self.area <= 0.0
        {
            // R_s = 0 divides by the series resistance in the stamp (audit M3) — unlike
            // a diode, a solar module here has no series-less path.
            return Err(format!(
                "devices: solar module {:?} needs cells, I_sc, V_oc, a, R_p, area > 0, R_s > 0",
                self.name
            ));
        }
        Ok(SolarModule {
            cells: self.cells,
            short_circuit: self.short_circuit,
            open_circuit: self.open_circuit,
            current_coefficient: self.current_coefficient,
            voltage_coefficient: self.voltage_coefficient,
            ideality: self.ideality,
            series: self.series,
            parallel: self.parallel,
            area: self.area,
        })
    }
}

impl MachineDef {
    fn build(&self) -> Result<DcMachine, String> {
        head(
            "machine",
            &self.name,
            &[
                self.constant,
                self.resistance,
                self.inductance,
                self.inertia,
                self.friction,
            ],
        )?;
        if self.constant <= 0.0
            || self.resistance < 0.0
            || self.inductance < 0.0
            || self.inertia < 0.0
            || self.friction < 0.0
            || self.inertia + self.friction <= 0.0
        {
            // J = b = 0 divides by the rotor denominator J·a₀/h + b on its own rotor
            // (audit M3); either alone carries it. (A hand-built machine with both
            // zero is lawful only on a drivetrain shaft, which is not a catalogue row.)
            return Err(format!(
                "devices: machine {:?} needs k > 0, R_a/L_a >= 0, and inertia or friction > 0",
                self.name
            ));
        }
        Ok(DcMachine {
            constant: self.constant,
            resistance: self.resistance,
            inductance: self.inductance,
            inertia: self.inertia,
            friction: self.friction,
        })
    }
}

/// The names of one kind's rows.
fn names<T>(rows: &[(String, T)]) -> Vec<String> {
    rows.iter().map(|(n, _)| n.clone()).collect()
}

/// No name twice within one kind.
fn reject_repeat(kind: &str, names: &[String]) -> Result<(), String> {
    let mut sorted: Vec<&str> = names.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    if let Some(pair) = sorted.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("devices: {kind} {} defined twice", pair[0]));
    }
    Ok(())
}

impl DeviceTable {
    /// Reads a catalogue file's text.
    ///
    /// # Errors
    /// If it does not parse (an unknown or missing field included), a number is invalid,
    /// an OCV table does not increase, or a name repeats within its kind.
    pub fn parse(text: &str) -> Result<Self, String> {
        let defs: DevicesDef = ron::from_str(text).map_err(|e| format!("devices: {e}"))?;
        let mut table = Self::default();
        for def in &defs.diodes {
            table.diodes.push((def.name.clone(), def.build()?));
        }
        for def in &defs.batteries {
            table.batteries.push((def.name.clone(), def.build()?));
        }
        for def in &defs.solar_modules {
            table.solar_modules.push((def.name.clone(), def.build()?));
        }
        for def in &defs.machines {
            table.machines.push((def.name.clone(), def.build()?));
        }
        for def in &defs.electrolyzers {
            table.electrolyzers.push((def.name.clone(), def.build()?));
        }
        for def in &defs.induction_motors {
            table
                .induction_motors
                .push((def.name.clone(), def.build()?));
        }
        for (kind, taken) in [
            ("diode", names(&table.diodes)),
            ("battery", names(&table.batteries)),
            ("solar module", names(&table.solar_modules)),
            ("machine", names(&table.machines)),
            ("electrolyzer", names(&table.electrolyzers)),
            ("induction motor", names(&table.induction_motors)),
        ] {
            reject_repeat(kind, &taken)?;
        }
        Ok(table)
    }

    /// The devices the game ships with.
    ///
    /// # Panics
    /// If the shipped data is broken (a test keeps it whole).
    pub fn reference() -> Self {
        Self::parse(REFERENCE).expect("the shipped devices parse")
    }

    /// The diode named `name`, if the catalogue states one.
    pub fn diode(&self, name: &str) -> Option<Diode> {
        self.diodes.iter().find(|(n, _)| n == name).map(|(_, d)| *d)
    }

    /// The battery named `name`, if the catalogue states one.
    pub fn battery(&self, name: &str) -> Option<Battery> {
        self.batteries
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, b)| b.clone())
    }

    /// The solar module named `name`, if the catalogue states one.
    pub fn solar(&self, name: &str) -> Option<SolarModule> {
        self.solar_modules
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, m)| *m)
    }

    /// The DC machine named `name`, if the catalogue states one.
    pub fn machine(&self, name: &str) -> Option<DcMachine> {
        self.machines
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, m)| *m)
    }

    /// The electrolyzer stack named `name`, if the catalogue states one.
    pub fn electrolyzer(&self, name: &str) -> Option<Electrolyzer> {
        self.electrolyzers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, c)| *c)
    }

    /// The induction motor named `name`, if the catalogue states one.
    pub fn induction_motor(&self, name: &str) -> Option<InductionMotor> {
        self.induction_motors
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, m)| *m)
    }
}

#[cfg(test)]
#[path = "device_table_tests.rs"]
mod tests;
