//! Coulomb friction between material pairs (`data/friction.ron`, LAWS law 2):
//! a symmetric pack table. An explicit `(a, b)` entry wins; otherwise the pair
//! value is the geometric mean of the two self values `μ(a,a)` and `μ(b,b)` —
//! the combination the contact kernel already applies to two bodies' surface
//! values (`creeer_physics::world::pass`), so a body built with its self value
//! meets the same law at contact time.

use creeer_data::Data;
use creeer_data::merge::{Step, ron_list};
use serde::Deserialize;
use std::collections::BTreeMap;

/// One pack row: the friction of `a` on `b` (and `b` on `a`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PairDef {
    a: String,
    b: String,
    /// Coulomb coefficient (dimensionless), dry unless the file's comments say so.
    mu: f64,
    /// Percussion spark yield of a strike of `a` on `b` (and `b` on `a`): the
    /// fraction of the strike's mechanical energy delivered as spark heat to
    /// nearby fuel. Omitted rows carry none (0.0).
    #[serde(default)]
    spark_yield: f64,
}

/// The merged friction pairs of every pack (`friction.ron`), with each pair's
/// percussion spark yield alongside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrictionTable {
    pairs: BTreeMap<(String, String), f64>,
    sparks: BTreeMap<(String, String), f64>,
}

/// The canonical (order-free) key of a pair.
fn canonical(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_owned(), b.to_owned())
    } else {
        (b.to_owned(), a.to_owned())
    }
}

impl FrictionTable {
    /// Reads one pack file's pairs.
    ///
    /// # Errors
    /// If it does not parse, a coefficient is outside [0, 1.5], or a pair repeats.
    pub fn parse(text: &str) -> Result<Self, String> {
        let defs: Vec<PairDef> = ron::from_str(text).map_err(|e| format!("friction: {e}"))?;
        Self::from_defs(defs)
    }

    /// The friction pairs of every pack of `data` (table `friction`, `friction.ron`):
    /// later packs replace a pair of the same two materials.
    ///
    /// # Errors
    /// As [`Self::parse`], or if a file does not parse.
    pub fn from_data(data: &Data) -> Result<Self, String> {
        let mut pairs: BTreeMap<(String, String), f64> = BTreeMap::new();
        let mut sparks: BTreeMap<(String, String), f64> = BTreeMap::new();
        for step in &data.table("friction", "friction.ron").steps {
            match step {
                Step::File { pack, path, text } => {
                    let origin = format!("{pack}: {path}");
                    let defs: Vec<PairDef> =
                        ron_list(text).map_err(|e| format!("{origin}: {e}"))?;
                    let mut seen: Vec<(String, String)> = Vec::new();
                    for def in defs {
                        let key = canonical(&def.a, &def.b);
                        if seen.contains(&key) {
                            return Err(format!(
                                "{origin}: pair {:?} defined twice",
                                (def.a.as_str(), def.b.as_str())
                            ));
                        }
                        check_mu(def.mu).map_err(|e| format!("{origin}: {e}"))?;
                        check_spark(def.spark_yield).map_err(|e| format!("{origin}: {e}"))?;
                        seen.push(key.clone());
                        sparks.insert(key.clone(), def.spark_yield);
                        pairs.insert(key, def.mu);
                    }
                }
                Step::Remove { names, .. } => {
                    // A manifest takes a pair out by its two ids joined with '+'.
                    for name in names.iter() {
                        if let Some((a, b)) = name.split_once('+') {
                            let key = canonical(a, b);
                            pairs.remove(&key);
                            sparks.remove(&key);
                        }
                    }
                }
            }
        }
        Ok(Self { pairs, sparks })
    }

    fn from_defs(defs: Vec<PairDef>) -> Result<Self, String> {
        let mut pairs: BTreeMap<(String, String), f64> = BTreeMap::new();
        let mut sparks: BTreeMap<(String, String), f64> = BTreeMap::new();
        for def in defs {
            check_mu(def.mu)?;
            check_spark(def.spark_yield)?;
            let key = canonical(&def.a, &def.b);
            if pairs.insert(key.clone(), def.mu).is_some() {
                return Err(format!(
                    "friction: pair {:?} defined twice",
                    (def.a.as_str(), def.b.as_str())
                ));
            }
            sparks.insert(key, def.spark_yield);
        }
        Ok(Self { pairs, sparks })
    }

    /// Every pair entry, for the validator.
    pub fn pairs(&self) -> impl Iterator<Item = (&str, &str, f64)> {
        self.pairs
            .iter()
            .map(|((a, b), &mu)| (a.as_str(), b.as_str(), mu))
    }

    /// The explicit entry for the pair, if the packs state one.
    pub fn pair(&self, a: &str, b: &str) -> Option<f64> {
        self.pairs.get(&canonical(a, b)).copied()
    }

    /// A material's friction against itself (what a body of it carries).
    pub fn self_mu(&self, a: &str) -> Option<f64> {
        self.pair(a, a)
    }

    /// The friction of `a` on `b`: the explicit pair if stated, else the geometric
    /// mean of the self values (the kernel's own combination).
    pub fn friction(&self, a: &str, b: &str) -> Option<f64> {
        if let Some(mu) = self.pair(a, b) {
            return Some(mu);
        }
        let (x, y) = (self.self_mu(a)?, self.self_mu(b)?);
        Some((x * y).sqrt())
    }

    /// The percussion spark yield of a strike of `a` on `b` (and `b` on `a`):
    /// the fraction of the strike's mechanical energy delivered as spark heat,
    /// dimensionless. Only an explicit pair row states one: a pair the packs
    /// leave unstated sparks nothing, with no geometric-mean or self-pair
    /// fallback (LAWS law 2: behaviour comes from data rows, not combination).
    pub fn spark_yield(&self, a: &str, b: &str) -> f64 {
        self.sparks.get(&canonical(a, b)).copied().unwrap_or(0.0)
    }
}

fn check_mu(mu: f64) -> Result<(), String> {
    if (0.0..=1.5).contains(&mu) {
        Ok(())
    } else {
        Err(format!("friction: μ {mu} outside [0, 1.5]"))
    }
}

fn check_spark(y: f64) -> Result<(), String> {
    if y.is_finite() && (0.0..=0.5).contains(&y) {
        Ok(())
    } else {
        Err(format!("friction: spark yield {y} outside [0, 0.5]"))
    }
}
