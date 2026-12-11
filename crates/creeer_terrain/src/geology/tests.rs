use crate::Planet;
use crate::elevation::fibonacci_sphere;
use crate::tiles::TileKey;
use creeer_materials::elements::atomic_number;
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn home() -> &'static Planet {
    static PLANET: OnceLock<Planet> = OnceLock::new();
    PLANET.get_or_init(|| {
        Planet::load(&creeer_data::Data::base(), "planets/home.ron").expect("loads")
    })
}

#[test]
fn computed_rock_densities_match_measured_ones() {
    // Typical bulk densities (kg/m³) from rock-physics tables (e.g. Schön 2015).
    let rocks = &home().geology.rocks;
    for (name, lo, hi) in [
        ("granite", 2600.0, 2750.0),
        ("basalt", 2750.0, 3050.0),
        ("gabbro", 2850.0, 3100.0),
        ("peridotite", 3150.0, 3350.0),
        ("sandstone", 2100.0, 2450.0),
        ("shale", 2300.0, 2600.0),
        ("limestone", 2300.0, 2600.0),
        ("marble", 2650.0, 2750.0),
        ("schist", 2700.0, 3000.0),
        ("gneiss", 2650.0, 2850.0),
        ("soil", 1300.0, 1600.0),
        ("rock salt", 2100.0, 2250.0),
        ("coal", 1200.0, 1500.0),
        ("banded iron formation", 3300.0, 3900.0),
        // Lunar samples: regolith 1.5–1.9 t/m³, anorthosite 2.6–2.8, high-Ti basalt 3.1–3.4.
        ("regolith", 1400.0, 1900.0),
        ("anorthosite", 2600.0, 2800.0),
        ("ilmenite basalt", 3050.0, 3350.0),
    ] {
        let rock = &rocks.rocks[usize::from(rocks.rock(name).expect(name))];
        assert!(
            (lo..=hi).contains(&rock.density),
            "{name}: {} kg/m³",
            rock.density
        );
    }
}

#[test]
fn ore_grades_are_realistic() {
    // Mass fractions of the payable element at a deposit's average grade.
    let rocks = &home().geology.rocks;
    let grade = |rock: &str, element: &str| {
        rocks.element_fraction(
            rocks.rock(rock).expect(rock),
            atomic_number(element).expect(element),
        )
    };
    let cu = grade("porphyry copper ore", "Cu");
    assert!((0.003..0.012).contains(&cu), "porphyry Cu {cu}");
    let mo = grade("porphyry copper ore", "Mo");
    assert!((0.0002..0.001).contains(&mo), "porphyry Mo {mo}");
    // High-titanium mare basalt: TiO₂ 9–14 %, Ti 5.4–8.4 %.
    let ti = grade("ilmenite basalt", "Ti");
    assert!((0.05..0.09).contains(&ti), "ilmenite basalt Ti {ti}");
    let fe = grade("banded iron formation", "Fe");
    assert!((0.35..0.55).contains(&fe), "BIF Fe {fe}");
    let ni = grade("nickel sulfide ore", "Ni");
    assert!((0.008..0.025).contains(&ni), "Ni sulfide Ni {ni}");
    let u = grade("uranium sandstone", "U");
    assert!((0.0005..0.004).contains(&u), "sandstone U {u}");
    let al = grade("laterite bauxite", "Al");
    assert!((0.22..0.35).contains(&al), "bauxite Al {al}");
    // Placer gold in grams per tonne.
    let au = grade("gold placer gravel", "Au") * 1e6;
    assert!((0.3..5.0).contains(&au), "placer Au {au} g/t");
    let c = grade("coal", "C");
    assert!((0.55..0.85).contains(&c), "coal C {c}");
}

#[test]
fn every_province_occurs_and_ocean_crust_lies_deep() {
    let planet = home();
    let g = &planet.geology;
    let mut counts = vec![0usize; g.provinces.len()];
    for up in fibonacci_sphere(6000) {
        let h = g.elevation_at(up);
        let province = g.province_at(up, h);
        counts[province] += 1;
        if g.provinces[province].name == "oceanic crust" {
            assert!(h < -1000.0, "oceanic crust at {h} m");
        }
    }
    for (p, &n) in g.provinces.iter().zip(&counts) {
        assert!(n > 30, "province {} covers only {n} of 6000 points", p.name);
    }
}

#[test]
fn columns_run_from_the_top_layer_down_to_the_basement() {
    let g = &home().geology;
    for (i, province) in g.provinces.iter().enumerate() {
        let p = creeer_math::glam::DVec3::new(0.3, 0.7, -0.6).normalize() * 500_000.0;
        let order: Vec<u16> = province.column.iter().map(|l| l.rock).collect();
        assert_eq!(g.column_rock(i, p, 0.0, 1.0), order[0], "{}", province.name);
        assert_eq!(
            g.column_rock(i, p, 20_000.0, 1.0),
            *order.last().expect("layers")
        );
        if province.folds.is_none() {
            // Walking down meets the layers in their order.
            let mut position = 0;
            for step in 0..4000 {
                let rock = g.column_rock(i, p, f64::from(step), 1.0);
                while order[position] != rock {
                    position += 1;
                    assert!(position < order.len(), "{}: out of order", province.name);
                }
            }
        }
    }
}

#[test]
fn every_deposit_kind_occurs_where_its_rules_allow() {
    let planet = home();
    let g = &planet.geology;
    let mut found: BTreeMap<&str, usize> = BTreeMap::new();
    for (kind, k) in g.deposits.iter().enumerate() {
        let kind = u16::try_from(kind).expect("few");
        let n = 1u32 << k.level;
        for face in 0..6 {
            for i in 0..n {
                for j in 0..n {
                    let key = TileKey {
                        face,
                        level: k.level,
                        i,
                        j,
                    };
                    let Some(d) = g.generate_deposit(kind, key) else {
                        continue;
                    };
                    *found.entry(&k.name).or_default() += 1;
                    let up = d.center.normalize();
                    let h = g.elevation_at(up);
                    assert!(k.provinces.contains(&g.province_at(up, h)), "{}", k.name);
                    assert!(h >= k.elevation.0 && h <= k.elevation.1, "{}", k.name);
                    let depth = planet.datum.radius(up) + h - d.center.length();
                    assert!(depth >= k.depth.0 - 1e-6 && depth <= k.depth.1 + 1e-6);
                    // The core is ore at the top grade; well outside is not.
                    let core = g.sample(d.center, h, &[d], 1.0);
                    assert_eq!(core.rock, k.rock, "{}", k.name);
                    let grade = core.deposit.expect("inside").grade;
                    assert!((grade - 2.5).abs() < 1e-9);
                    let outside = d.center + d.axes[2] * (d.radii.z * 1.6);
                    assert!(d.hit(outside, g).is_none(), "{}", k.name);
                }
            }
        }
    }
    println!("deposits on the planet: {found:?}");
    for k in &g.deposits {
        assert!(
            found.get(k.name.as_str()).copied().unwrap_or(0) > 0,
            "no {}",
            k.name
        );
    }
}

#[test]
fn deposits_near_finds_the_deposit_around_a_point() {
    let g = &home().geology;
    // Find some deposit, then look it up from a point inside it, near its rim.
    let k = g
        .deposits
        .iter()
        .position(|k| k.name == "coal seam")
        .expect("coal");
    let kind = u16::try_from(k).expect("few");
    let n = 1u32 << g.deposits[k].level;
    let d = (0..n * n)
        .find_map(|c| {
            g.generate_deposit(
                kind,
                TileKey {
                    face: 2,
                    level: g.deposits[k].level,
                    i: c % n,
                    j: c / n,
                },
            )
        })
        .expect("a coal seam on face +Y");
    let p = d.center + d.axes[0] * (0.7 * d.radii.x);
    let near = g.deposits_near(p, 0.0);
    assert!(near.contains(&d), "the seam itself is found");
}

/// On a steep slope the soil cover scales away (`rock_at`'s sample), exposing a shallow
/// deposit: the rock and its deposit hit (grade) must come from that same sample, not
/// from a full-cover sample still buried in the soil column. Home's own shallow deposits
/// sit on flat ground (and its slopes over 25° almost nowhere), so the world here is
/// synthetic: steep relief, a 2 m soil over granite, and a placer lens whose top reaches
/// 0.5 m down, placed (by seed search) on a steep slope.
#[test]
fn rock_deposit_agrees_with_the_slope_scaled_sample() {
    use crate::Terrain;
    use crate::elevation::{Elevation, Layer as Relief, LayerKind, Octaves};
    use crate::geology::deposits::DepositKind;
    use crate::geology::{Layer, Province};
    use crate::noise::Perlin;
    use crate::terrain::natural_slope;
    use std::sync::{Arc, Mutex};

    // Relief steep everywhere: ±3 km over 1.5 km wavelengths slopes past 40° in places.
    let steep = Arc::new(Elevation::new(
        home().elevation.radius,
        7,
        Octaves {
            wavelength: 900_000.0,
            octaves: 2,
            gain: 0.5,
        },
        vec![(0.0, -2000.0), (0.5, 0.0), (1.0, 2000.0)],
        vec![Relief {
            name: "steep".to_owned(),
            kind: LayerKind::Fbm,
            noise: Octaves {
                wavelength: 1_500.0,
                octaves: 3,
                gain: 0.5,
            },
            amplitude: 3_000.0,
            mask: None,
            land_only: false,
        }],
    ));

    fn synthetic(seed: u64, elevation: &Arc<Elevation>) -> crate::geology::Geology {
        let home = home();
        let rocks = home.geology.rocks.clone();
        let soil = rocks.rock("soil").expect("soil");
        let granite = rocks.rock("granite").expect("granite");
        let noise = |i: u64| Perlin::new(seed ^ 0x6765_6f6c_6f67_7900 ^ i.wrapping_mul(0x9e37));
        crate::geology::Geology {
            rocks,
            provinces: vec![Province {
                name: "test".to_owned(),
                elevation: (f64::NEG_INFINITY, f64::INFINITY),
                bias: 0.0,
                folds: None,
                column: vec![
                    Layer {
                        rock: soil,
                        thickness: (2.0, 2.0),
                    },
                    Layer {
                        rock: granite,
                        thickness: (f64::INFINITY, f64::INFINITY),
                    },
                ],
            }],
            deposits: vec![DepositKind {
                name: "test placer".to_owned(),
                rock: granite,
                provinces: vec![0],
                elevation: (f64::NEG_INFINITY, f64::INFINITY),
                latitude: (0.0, std::f64::consts::FRAC_PI_2),
                level: 0,
                chance: 1.0,
                size: (100.0, 100.0),
                thickness: (2.0, 2.0),
                depth: (1.5, 1.5),
                irregularity: 0.0,
            }],
            elevation: Arc::clone(elevation),
            datum: home.datum,
            radius: home.elevation.radius,
            seed,
            province_noise: Octaves {
                wavelength: 900_000.0,
                octaves: 2,
                gain: 0.5,
            },
            variation: 30_000.0,
            province_noises: vec![noise(0)],
            layer_noises: (100..116).map(noise).collect(),
            fold_noise: noise(200),
            outline_noise: noise(201),
            deposit_cache: Mutex::new(std::collections::HashMap::new()),
        }
    }

    // The reference terrain carries the steep relief (its heights place the probes);
    // only the geology under test is replaced, per seed below.
    let home_ref = home();
    let reference = Terrain::new(Planet {
        name: "test".to_owned(),
        seed: 0,
        radius: home_ref.radius,
        mu: home_ref.mu,
        sidereal_day: home_ref.sidereal_day,
        axial_tilt: home_ref.axial_tilt,
        datum: home_ref.datum,
        elevation: Arc::clone(&steep),
        geology: synthetic(0, &steep),
        atmosphere: None,
        ocean: None,
    });
    let mut candidate = None;
    'search: for seed in 0..256u64 {
        let g = synthetic(seed, &steep);
        for face in 0..6 {
            let key = TileKey {
                face,
                level: 0,
                i: 0,
                j: 0,
            };
            let Some(d) = g.generate_deposit(0, key) else {
                continue;
            };
            for axis in 0..2 {
                for s in [0.0, 0.3, -0.3, 0.6, -0.6, 0.9, -0.9] {
                    let column = if axis == 0 {
                        d.center + d.axes[0] * (d.radii.x * s)
                    } else {
                        d.center + d.axes[1] * (d.radii.y * s)
                    };
                    let up = column.normalize();
                    let surface = up
                        * (reference.planet().datum.radius(up) + reference.surface_height(column));
                    for depth in [0.2, 0.5, 0.8, 1.1, 1.4, 1.7] {
                        let p = surface - up * depth;
                        if d.hit(p, &g).is_none() {
                            continue;
                        }
                        let slope = natural_slope(
                            &reference.planet().datum,
                            &mut reference.heights().sampler(1.0),
                            p,
                        );
                        let cover = crate::geology::Geology::cover_on_slope(slope);
                        if cover >= 0.5 {
                            continue;
                        }
                        let h = reference.surface_height(p);
                        let scaled = g.sample(p, h, &[d], cover);
                        let Some(hit) = scaled.deposit else { continue };
                        if (hit.grade - 1.0).abs() < 0.05 {
                            continue;
                        }
                        let full = g.sample(p, h, &[d], 1.0);
                        if full.rock == scaled.rock && full.deposit == scaled.deposit {
                            continue; // full cover agrees: not the disputed band
                        }
                        candidate = Some((seed, p, scaled.rock, scaled.deposit));
                        break 'search;
                    }
                }
            }
        }
    }
    let (seed, p, rock, hit) = candidate.expect("a steep shallow outcrop in 256 seeds");
    let terrain = Terrain::new(Planet {
        name: "test".to_owned(),
        seed,
        radius: home_ref.radius,
        mu: home_ref.mu,
        sidereal_day: home_ref.sidereal_day,
        axial_tilt: home_ref.axial_tilt,
        datum: home_ref.datum,
        elevation: Arc::clone(&steep),
        geology: synthetic(seed, &steep),
        atmosphere: None,
        ocean: None,
    });
    assert_eq!(terrain.rock_deposit(p), Some((rock, hit)));
}

#[test]
fn geology_is_bit_identical_across_platforms() {
    let planet = home();
    let g = &planet.geology;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for up in fibonacci_sphere(200) {
        let h = g.elevation_at(up);
        for depth in [0.5, 5.0, 60.0, 400.0, 2500.0] {
            let s = g.sample_at(up * (planet.datum.radius(up) + h - depth), h);
            for b in s.rock.to_le_bytes() {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    assert_eq!(hash, 0xfecb_5508_b282_88eb, "geology hash {hash:#018x}");
}
