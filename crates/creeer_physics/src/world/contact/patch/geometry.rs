//! Shared face quadrature. Rigid contact needs exactly this geometry, while
//! deformable contact additionally builds the pressure and damping operators.
use super::{Arc, DVec3, Domain, FACING, Sampled, weights};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Geometry {
    pub(super) punch: f64,
    pub(super) modulus: f64,
    pub first: usize,
    pub area: f64,
    pub(super) own: f64,
    pub triangles: Vec<(f64, [[f64; 4]; 3])>,
    pub sampled: Option<Arc<Sampled>>,
}

impl Geometry {
    pub fn new(
        first: usize,
        corners: [DVec3; 4],
        domain: &Domain,
        normal: DVec3,
        modulus: f64,
    ) -> Self {
        let at = |w: [f64; 4]| (0..4).map(|k| corners[k] * w[k]).sum::<DVec3>();
        // The domain in triangles: as given over curved ground, else fanned from its centre.
        let given: Vec<[[f64; 4]; 3]> = match domain.sampled() {
            Some(sampled) => sampled
                .triangles
                .iter()
                .map(|t| t.map(|i| weights(sampled.vertices[i])))
                .collect(),
            None => {
                let points: Vec<[f64; 4]> = domain.points().iter().copied().map(weights).collect();
                let n = f64::from(u32::try_from(points.len()).expect("a few corners"));
                let centre: [f64; 4] =
                    std::array::from_fn(|k| points.iter().map(|w| w[k]).sum::<f64>() / n);
                (0..points.len())
                    .map(|i| [centre, points[i], points[(i + 1) % points.len()]])
                    .collect()
            }
        };
        let (mut own, mut projected) = (0.0, 0.0);
        let mut triangles = Vec::with_capacity(given.len());
        for w in given {
            let half = (at(w[1]) - at(w[0])).cross(at(w[2]) - at(w[0])) * 0.5;
            let area = half.dot(normal).abs();
            own += half.length();
            projected += area;
            triangles.push((area, w));
        }
        let facing = ((projected / own.max(1e-30) - FACING) / FACING).clamp(0.0, 1.0);
        let punch = facing * facing * (3.0 - 2.0 * facing) * 2.0 * modulus;
        Self {
            punch,
            modulus: punch / (std::f64::consts::PI * own.max(1e-12)).sqrt(),
            first,
            triangles,
            area: projected,
            own,
            sampled: domain.sampled().cloned(),
        }
    }

    /// The uncapped material energy carried by World::leave. This is the energy
    /// term of Patch::material with no need for its gradient or stiffness.
    pub fn energy(&self, depths: [f64; 4], measured: &[f64]) -> f64 {
        use super::super::integrals::square_integral;
        let check = if measured.is_empty() {
            &depths[..]
        } else {
            measured
        };
        if check.iter().all(|&d| d <= 0.0) {
            return 0.0;
        }
        let sampled = self.sampled.as_ref().filter(|_| !measured.is_empty());
        let mut energy = 0.0;
        for (t, &(area, w)) in self.triangles.iter().enumerate() {
            let f = std::array::from_fn(|j| {
                let blend = (0..4).map(|k| w[j][k] * depths[k]).sum::<f64>();
                // Preserve the measured law's offset and addition, including rounding.
                let offset = sampled.map_or(0.0, |s| measured[s.triangles[t][j]] - blend);
                blend + offset
            });
            if f.iter().any(|&d| d > 0.0) {
                energy += 0.5 * self.modulus * square_integral(f, area).0;
            }
        }
        energy
    }
}

#[test]
fn rigid_energy_matches_uncapped_patch_bit_for_bit() {
    let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Z, DVec3::Z];
    let points = vec![[0.0, 0.0], [0.7, 0.0], [1.0, 0.9], [0.0, 1.0]];
    let sampled = Domain::Sampled(Arc::new(Sampled {
        points: points.clone(),
        vertices: points.clone(),
        feet: corners.map(|p| (p, DVec3::Y)).to_vec(),
        bend: super::DMat3::ZERO,
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    }));
    for domain in [Domain::WHOLE, Domain::part(&points), sampled] {
        let p = super::Patch::new(0, corners, &domain, DVec3::Y, 1.0e9);
        let g = Geometry::new(0, corners, &domain, DVec3::Y, 1.0e9);
        assert_eq!(p.triangles, g.triangles);
        assert_eq!(p.area.to_bits(), g.area.to_bits());
        for i in -10..=10 {
            let d = f64::from(i) * 0.0001;
            let depths = [d, 0.0007 + d, d - 0.0003, d + 0.0001];
            let samples = [d - 0.0006, d, d + 0.0005, d - 0.0001];
            let m: &[f64] = if g.sampled.is_some() { &samples } else { &[] };
            assert_eq!(
                p.evaluate_on(depths, m).0.to_bits(),
                g.energy(depths, m).to_bits()
            );
        }
    }
}
