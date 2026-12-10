//! A tree grown from its species and a seed (`docs/adr/0031-trees.md`, decision 2). In the
//! tree's frame: its base at the origin, its stem up +z.
//!
//! - **The stem** tapers from its diameter at breast height (1.3 m) to its top as
//!   r(z) = r₁.₃·((H − z)/(H − 1.3))^taper (taper ½ a paraboloid, 1 a cone); its height H from
//!   the diameter by the species' height curve.
//! - **Branches** leave from nodes along the live crown, `spacing` apart: a whorl of several, or
//!   one (alternate, a golden angle on from the last). Their bases share what the stem loses in
//!   section across the node (Leonardo's rule: the area of a stem below a fork is the sum of the
//!   areas above it; Eloy 2011), and their reach follows the crown's outline. The nodes, branches
//!   and centreline now come from the archetype skeleton (`skeleton.rs`), scaled to this tree;
//!   this file keeps the stem's analytic mass integrals and the biomass sharing.
//! - **Mass**: the branches' and foliage's fresh biomass from the diameter (the species' biomass
//!   functions), shared among the branches: wood by each branch's section times its length,
//!   foliage by its section (the pipe model: foliage in proportion to the sapwood that feeds it,
//!   Shinozaki et al. 1964).

use super::skeleton::{self, Skeleton, StemRingData};
use super::species::Species;
use super::spine;
use creeer_math::det;
use creeer_math::glam::{DMat3, DVec2, DVec3};

/// Slices a stem span is integrated over.
const SLICES: usize = 48;

/// A branch, leaving its node's height on the stem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Branch {
    /// Its direction about the stem (rad, from the tree's +x towards +y) and from the stem's up
    /// (rad).
    pub azimuth: f64,
    pub angle: f64,
    /// Its length and its radius at the base (m).
    pub length: f64,
    pub radius: f64,
    /// Its fresh wood and foliage (kg).
    pub wood: f64,
    pub foliage: f64,
}

impl Branch {
    /// Its unit direction in the tree's frame.
    pub fn direction(&self) -> DVec3 {
        let (sa, ca) = det::sin_cos(self.angle);
        let (sz, cz) = det::sin_cos(self.azimuth);
        DVec3::new(sa * cz, sa * sz, ca)
    }

    /// Its mass (kg).
    pub fn mass(&self) -> f64 {
        self.wood + self.foliage
    }
}

/// Where branches leave the stem.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Height above the base (m).
    pub z: f64,
    pub branches: Vec<Branch>,
}

/// A grown tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    /// Its diameter at breast height and its height (m).
    pub dbh: f64,
    pub height: f64,
    /// Where its live crown begins (m above the base).
    pub crown_base: f64,
    /// Its stem's taper, and its wood's density (kg/m³).
    pub taper: f64,
    pub density: f64,
    pub nodes: Vec<Node>,
    /// How its lean tips the line of gravity at a section (m per m up the stem, stem-local
    /// `(x, y)`; `spine::gravity_tilt`): the share of a cut load's eccentricity that is the
    /// trunk's own lean, on top of the crown's asymmetry.
    pub tilt: DVec2,
    /// Its centreline's bow at mid-height (m, stem-local `(x, y)`, `centreline_at(height/2)`):
    /// the wood above a cut is bowed this far aside of the section's centre.
    pub bow: DVec2,
    /// The archetype skeleton this tree is scaled from (`None` for a reference `stem_only`):
    /// its curved branch branches are what the crown draws, at the fall and standing alike.
    pub skeleton: Option<Skeleton>,
    /// Its stem's centreline rings scaled to this tree (mean fluted radius): the profile the
    /// promoted stem solid, the trunk boxes, the hull and the aim all read.
    pub stem_rings: Vec<StemRingData>,
    /// Centreline samples base to top, scaled (the stem's line above a crown split).
    pub spine_points: Vec<DVec3>,
}

impl Tree {
    /// A tree of `species` and diameter `dbh` (m): its shape is its variant archetype's
    /// skeleton (`skeleton::variant`) scaled by the renderer's instance scale, so the mesh it
    /// stands as, the branches it falls with and the stem solid it promotes from are one shape.
    /// Its own `seed` still sets its lean (`tilt`, per-tree) and which archetype it wears.
    pub fn grow(species: &Species, seed: u64, dbh: f64) -> Self {
        let height = species.height_at(dbh);
        let crown_base = height * (1.0 - species.crown.ratio);
        let (variant, _band_dbh) = skeleton::shape_of(species, seed, dbh);
        let skel = skeleton::variant(species, variant);
        let (r_scale, h_scale) = skeleton::instance_scale(species, &skel, dbh);
        let scale_pt = |p: DVec3| DVec3::new(p.x * r_scale, p.y * r_scale, p.z * h_scale);
        let stem_rings: Vec<StemRingData> = skel.branches.first().map_or_else(Vec::new, |trunk| {
            trunk
                .nodes
                .iter()
                .map(|n| StemRingData {
                    centre: scale_pt(n.pos),
                    radius: n.mean_radius * r_scale,
                    flare: n.flare,
                    ao: n.ao,
                })
                .collect()
        });
        let spine_points: Vec<DVec3> = skel.spine.iter().map(|&p| scale_pt(p)).collect();
        // Primary branches: the skeleton's bough records, grouped by node, scaled; each
        // branch's azimuth/angle/length from its scaled base→tip (its mass centre stays the
        // straight-branch approximation of `branch`).
        let mut nodes: Vec<Node> = Vec::new();
        for rec in &skel.records {
            let base = scale_pt(rec.base);
            let tip = scale_pt(rec.tip);
            let dir = tip - base;
            let length = dir.length().max(1e-6);
            let branch = Branch {
                azimuth: det::atan2(dir.y, dir.x),
                angle: det::acos((dir.z / length).clamp(-1.0, 1.0)),
                length,
                radius: rec.radius * r_scale,
                wood: 0.0,
                foliage: 0.0,
            };
            match nodes.last_mut() {
                Some(node) if (node.z - base.z).abs() < 1e-12 => node.branches.push(branch),
                _ => nodes.push(Node {
                    z: base.z,
                    branches: vec![branch],
                }),
            }
        }
        let mut tree = Self {
            dbh,
            height,
            crown_base,
            taper: species.taper,
            density: species.density,
            nodes,
            tilt: spine::gravity_tilt(seed, species.form.trunk_curve),
            bow: DVec2::ZERO,
            skeleton: Some(skel),
            stem_rings,
            spine_points,
        };
        tree.bow = tree.centreline_at(height * 0.5).truncate();
        // The crown's fresh biomass, shared out.
        let d = dbh * 100.0;
        let wood = species.branch_mass.of(d, height) * species.fresh;
        let foliage = species.foliage_mass.of(d, height) * species.fresh;
        let all = tree.nodes.iter().flat_map(|n| n.branches.iter());
        let (by_volume, by_area) = all.fold((0.0, 0.0), |(v, a), b| {
            let area = b.radius * b.radius;
            (v + area * b.length, a + area)
        });
        for b in tree.nodes.iter_mut().flat_map(|n| n.branches.iter_mut()) {
            let area = b.radius * b.radius;
            b.wood = wood * area * b.length / by_volume.max(f64::MIN_POSITIVE);
            b.foliage = foliage * area / by_area.max(f64::MIN_POSITIVE);
        }
        tree
    }

    /// Only its stem: no branches (what a trunk's boxes need, `felled.rs`). With no seed it
    /// stands straight (`tilt` and `bow` zero): a reference trunk, not a grown tree.
    pub fn stem_only(species: &Species, dbh: f64) -> Self {
        let height = species.height_at(dbh);
        // A straight reference stem on the skeleton's ring heights, with the species' flare
        // (no lobes: the plain flare factor). `lean`/`bow` zero, as before.
        let band = skeleton::band_of(species, dbh);
        #[allow(clippy::cast_precision_loss)]
        let maturity = (band as f64 * 0.5).clamp(0.0, 1.0);
        let flare_h = (species.form.flare_height * (0.75 + 0.45 * maturity)).clamp(0.55, 2.6);
        let mut ys = vec![-0.45, -0.12, 0.04, 0.22 * flare_h, 0.52 * flare_h, flare_h];
        for k in 1..=9usize {
            #[allow(clippy::cast_precision_loss)]
            let y = flare_h + (height - flare_h).max(0.4) * (k as f64 / 9.0);
            if y > *ys.last().unwrap_or(&0.0) + 0.05 && y < height {
                ys.push(y);
            }
        }
        ys.push(height);
        let stem_rings = ys
            .iter()
            .map(|&z| {
                let r_base = skeleton::radius_at(species, dbh, height, z.max(0.0)).max(0.012);
                let flare = skeleton::flare_at(species, flare_h, z);
                StemRingData {
                    centre: DVec3::new(0.0, 0.0, z),
                    radius: r_base * (1.0 + flare),
                    flare,
                    ao: 1.0,
                }
            })
            .collect();
        let spine_points = (0..=16usize)
            .map(|k| {
                #[allow(clippy::cast_precision_loss)]
                let z = height * (k as f64 / 16.0);
                DVec3::new(0.0, 0.0, z)
            })
            .collect();
        Self {
            dbh,
            height,
            crown_base: height * (1.0 - species.crown.ratio),
            taper: species.taper,
            density: species.density,
            nodes: Vec::new(),
            tilt: DVec2::ZERO,
            bow: DVec2::ZERO,
            skeleton: None,
            stem_rings,
            spine_points,
        }
    }

    /// The stem's radius at height `z` (m; none above the top).
    pub fn radius(&self, z: f64) -> f64 {
        let r = 0.5 * self.dbh;
        if z >= self.height {
            return 0.0;
        }
        r * det::pow((self.height - z) / (self.height - 1.3), self.taper)
    }

    /// The stem's mass between heights `from` and `to` (kg), its centre (tree frame) and its
    /// inertia about that centre (kg·m², tree frame axes).
    pub fn stem(&self, from: f64, to: f64) -> (f64, DVec3, DMat3) {
        let to = to.min(self.height);
        let (mass, centre) = self.stem_exact(from, to);
        // The inertia from slices (discs), about the exact centre.
        let mut lumps = Vec::with_capacity(SLICES);
        #[allow(clippy::cast_precision_loss)]
        let dz = (to - from) / SLICES as f64;
        for k in 0..SLICES {
            #[allow(clippy::cast_precision_loss)]
            let z = from + (k as f64 + 0.5) * dz;
            let r = self.radius(z);
            let m = self.density * std::f64::consts::PI * r * r * dz;
            // A disc's own: ½·m·r² about its axis, ¼·m·r² + m·dz²/12 across.
            let across = m * (0.25 * r * r + dz * dz / 12.0);
            let own = DMat3::from_diagonal(DVec3::new(across, across, 0.5 * m * r * r));
            lumps.push((m, DVec3::new(0.0, 0.0, z), own));
        }
        let (sliced, at, inertia) = combine(&lumps);
        // Moved from the slices' centre to the exact one, scaled to the exact mass.
        let r = DVec3::new(0.0, 0.0, at.z - centre.z);
        let shift = (DMat3::IDENTITY * r.dot(r) - outer(r, r)) * sliced;
        let inertia = (inertia + shift) * (mass / sliced.max(f64::MIN_POSITIVE));
        (mass, centre, inertia)
    }

    /// The stem's mass between `from` and `to` and its centre, exactly: with u = H − z,
    /// r² = r₁.₃²·(u/(H − 1.3))^(2·taper), so ∫u^k·r² dz is a power of u (so the masses of
    /// spans add up, to rounding: a cut's chips and its two pieces are the whole).
    pub fn stem_exact(&self, from: f64, to: f64) -> (f64, DVec3) {
        let (h, p2) = (self.height, 2.0 * self.taper);
        let r = 0.5 * self.dbh;
        let scale = self.density * std::f64::consts::PI * r * r / det::pow(h - 1.3, p2);
        let (ua, ub) = ((h - from).max(0.0), (h - to).max(0.0));
        let power = |k: f64| (det::pow(ua, p2 + k) - det::pow(ub, p2 + k)) / (p2 + k);
        let mass = scale * power(1.0);
        if mass <= 0.0 {
            return (0.0, DVec3::new(0.0, 0.0, from));
        }
        // ∫ z·r² dz = ∫ (H − u)·r² du.
        let moment = scale * (h * power(1.0) - power(2.0));
        (mass, DVec3::new(0.0, 0.0, moment / mass))
    }

    /// Branch `b` of node `node`'s mass at its centre (tree frame) and its inertia there: its
    /// wood a cone's (its centre a quarter of the way out), its foliage spread along it.
    pub fn branch(&self, node: &Node, b: &Branch) -> (f64, DVec3, DMat3) {
        let d = b.direction();
        let base = DVec3::new(0.0, 0.0, node.z);
        let at = |share: f64| base + d * (b.length * share);
        let rod = |m: f64, l: f64| (DMat3::IDENTITY - outer(d, d)) * (m * l * l / 12.0);
        combine(&[
            (b.wood, at(0.25), rod(b.wood, 0.5 * b.length)),
            (b.foliage, at(0.5), rod(b.foliage, b.length)),
        ])
    }

    /// The mass above height `z` (kg) and its centre (tree frame): what a cut there carries.
    pub fn above(&self, z: f64) -> (f64, DVec3) {
        let (m, c, _) = self.stem(z, self.height);
        let mut lumps = vec![(m, c, DMat3::ZERO)];
        for node in self.nodes.iter().filter(|n| n.z > z) {
            for b in &node.branches {
                let (m, c, _) = self.branch(node, b);
                lumps.push((m, c, DMat3::ZERO));
            }
        }
        let (m, c, _) = combine(&lumps);
        (m, c)
    }

    /// How many branches it has.
    pub fn branch_count(&self) -> usize {
        self.nodes.iter().map(|n| n.branches.len()).sum()
    }
}
/// x·yᵀ.
pub(crate) fn outer(x: DVec3, y: DVec3) -> DMat3 {
    DMat3::from_cols(x * y.x, x * y.y, x * y.z)
}

/// Lumps (mass, centre, own inertia about it) as one: its mass, centre and inertia about that
/// (the parallel axis theorem).
pub fn combine(lumps: &[(f64, DVec3, DMat3)]) -> (f64, DVec3, DMat3) {
    let mass: f64 = lumps.iter().map(|l| l.0).sum();
    if mass <= 0.0 {
        return (0.0, DVec3::ZERO, DMat3::ZERO);
    }
    let centre = lumps.iter().map(|l| l.1 * l.0).sum::<DVec3>() / mass;
    let mut inertia = DMat3::ZERO;
    for &(m, c, own) in lumps {
        let r = c - centre;
        inertia += own + (DMat3::IDENTITY * r.dot(r) - outer(r, r)) * m;
    }
    (mass, centre, inertia)
}
