//! What a player finds on foot from the spawn (ADR-0170): the nearest of each thing the first
//! tools are made of. Run by hand when the planet, its stones or its trees change:
//! `cargo test --release -p creeer_server what_lies_about_the_spawn -- --ignored --nocapture`.

use super::tests::world;
use super::*;
use creeer_math::det;
use creeer_sim::scatter::{Lying, Scatter};
use creeer_sim::trees::Forest;
use creeer_terrain::geology::deposits::tangent_frame;
use std::collections::BTreeMap;

/// How far loose things and trees are looked for, and the ground's rock (m).
const ON_FOOT: f64 = 2500.0;
const LAND: f64 = 12_000.0;

/// The nearest of each named thing: how far (m), its bearing (° east of north), how many.
type Nearest = BTreeMap<String, (f64, f64, usize)>;

fn seen(all: &mut Nearest, what: String, far: f64, bearing: f64) {
    let e = all.entry(what).or_insert((f64::MAX, 0.0, 0));
    e.2 += 1;
    if far < e.0 {
        (e.0, e.1) = (far, bearing);
    }
}

#[test]
#[ignore = "a table for ADR-0170, run by hand"]
fn what_lies_about_the_spawn() {
    let w = world();
    about(&w, w.spawn, ON_FOOT, LAND);
}

/// The table about `spawn`: what is loose or grows within `foot` m, the ground within `land` m.
fn about(w: &ServerWorld, spawn: DVec3, foot: f64, land: f64) {
    let terrain = &w.terrain;
    let up = spawn.normalize();
    let (east, north) = tangent_frame(up);
    let rocks = &terrain.planet().geology.rocks.rocks;
    let name = |r: Option<u16>| r.map_or("air", |r| rocks[usize::from(r)].name.as_str());
    println!("spawn {:.0} m high", terrain.surface_height(up));
    for d in [0.3, 1.5, 3.0, 6.0, 12.0, 30.0, 60.0, 120.0, 250.0] {
        println!("  {d} m down: {}", name(terrain.rock_at(spawn - up * d)));
    }
    let scatter = Scatter::from_data(&w.data, terrain).unwrap();
    let forest = Forest::from_data(&w.data, terrain)
        .unwrap()
        .with_clearing(spawn, 20.0);
    let place = |x: f64, y: f64| (spawn + east * x + north * y).normalize();
    let cells = |step: f64, reach: f64, look: &(dyn Fn(&mut Nearest, f64, f64) + Sync)| {
        #[allow(clippy::cast_possible_truncation)] // a few thousand
        let n = (reach / step) as i32;
        let threads = 10;
        let mut all = Nearest::new();
        std::thread::scope(|s| {
            let jobs: Vec<_> = (0..threads)
                .map(|t| {
                    s.spawn(move || {
                        let mut found = Nearest::new();
                        for i in (-n..=n).filter(|i| i.rem_euclid(threads) == t) {
                            for j in -n..=n {
                                let (x, y) = (f64::from(i) * step, f64::from(j) * step);
                                if det::hypot(x, y) <= reach {
                                    look(&mut found, x, y);
                                }
                            }
                        }
                        found
                    })
                })
                .collect();
            for (what, (far, bearing, n)) in jobs.into_iter().flat_map(|j| j.join().unwrap()) {
                seen(&mut all, what.clone(), far, bearing);
                all.get_mut(&what).unwrap().2 += n - 1;
            }
        });
        all
    };
    let polar = |x: f64, y: f64| {
        (
            det::hypot(x, y),
            det::atan2(x, y).to_degrees().rem_euclid(360.0),
        )
    };
    let loose = cells(8.0, foot, &|found, x, y| {
        let up = place(x, y);
        for l in scatter.in_cell(terrain, scatter.cell_of(up)) {
            let d = l.centre - spawn;
            let (far, bearing) = polar(d.dot(east), d.dot(north));
            match l.what {
                Lying::Stone { rock, size } if size.x > 0.06 => {
                    seen(
                        found,
                        format!("stone over 6 cm: {}", name(Some(rock))),
                        far,
                        bearing,
                    );
                }
                Lying::Branch { length, radius, .. }
                    if length > 0.5 && radius > 0.012 && radius < 0.02 =>
                {
                    seen(found, "branch fit for a haft".into(), far, bearing);
                }
                _ => {}
            }
        }
        for t in forest.in_cell(terrain, scatter.cell_of(up)) {
            let d = t.base - spawn;
            let (far, bearing) = polar(d.dot(east), d.dot(north));
            let species = &forest.species[usize::from(t.species)].name;
            let thick = match t.dbh {
                d if d < 0.06 => "under 6",
                d if d < 0.15 => "6 to 15",
                d if d < 0.3 => "15 to 30",
                _ => "over 30",
            };
            seen(found, format!("{species} {thick} cm"), far, bearing);
        }
    });
    let land = cells(100.0, land, &|found, x, y| {
        let up = place(x, y);
        let h = terrain.surface_height(up);
        let (far, bearing) = polar(x, y);
        let ground = up * (terrain.planet().radius + h);
        if h < 0.0 {
            seen(found, "sea".into(), far, bearing);
            return;
        }
        let top = terrain.rock_at(ground - up * 0.3);
        let below = (1..=4).find_map(|k| {
            let r = terrain.rock_at(ground - up * (3.0 * f64::from(k)))?;
            (Some(r) != top).then_some(r)
        });
        let what = format!("ground {} over {}", name(top), name(below));
        seen(found, what, far, bearing);
    });
    for (what, (far, bearing, n)) in loose.iter().chain(&land) {
        println!("{what:44} {far:7.0} m  {bearing:4.0} deg  {n} found");
    }
}

/// Where a game with nothing begins there is, within a walk of half a minute, what the first axe
/// is made of and trees thin enough for it; and the player has nothing but that.
#[test]
fn a_game_begun_with_nothing_has_an_axe_lying_about_it() {
    let mut w = world().with_nothing().expect("the packs name a start");
    let ada = w.avatar_of("ada");
    super::trees_tests::wait(&mut w, ada, 30);
    assert!(!w.creative && w.carried(ada).is_none(), "begun with more");
    let scatter = Scatter::from_data(&w.data, &w.terrain).unwrap();
    let near = |p: DVec3| (p - w.spawn).length() < 15.0;
    let (mut stones, mut hafts) = (0, 0);
    let rocks = &w.terrain.planet().geology.rocks.rocks;
    for l in (scatter.cells_near(w.spawn, 15.0).into_iter())
        .flat_map(|c| scatter.in_cell(&w.terrain, c))
        .filter(|l| near(l.centre))
    {
        match l.what {
            Lying::Stone { rock, size } => {
                let hard =
                    ["andesite", "obsidian"].contains(&rocks[usize::from(rock)].name.as_str());
                stones += usize::from(hard && size.max_element() > 0.1);
            }
            Lying::Branch { length, radius, .. } => {
                hafts += usize::from((0.5..1.3).contains(&length) && radius > 0.012);
            }
        }
    }
    let forest = w.forest().expect("trees");
    let thin = (forest.cells_near(w.spawn, 20.0).into_iter())
        .flat_map(|c| forest.in_cell(&w.terrain, c))
        .filter(|t| (t.base - w.spawn).length() < 20.0 && (0.1..0.2).contains(&t.dbh))
        .count();
    assert!(
        stones >= 3 && hafts >= 2 && thin >= 2,
        "{stones} {hafts} {thin}"
    );
}

/// The `k`th nearest thin tree about the start, cut through from the glade: how far it leans (deg)
/// eight seconds after.
fn cut_through_from_the_glade(k: usize) -> f64 {
    let mut w = world().with_nothing().expect("the packs name a start");
    let ada = w.avatar_of("ada");
    super::trees_tests::wait(&mut w, ada, 30);
    let (spawn, up) = (w.spawn, w.spawn.normalize());
    let forest = w.forest().expect("trees");
    let mut thin: Vec<_> = (forest.cells_near(spawn, 30.0).into_iter())
        .flat_map(|c| forest.in_cell(&w.terrain, c))
        .filter(|t| (0.12..0.2).contains(&t.dbh))
        .collect();
    let far = |t: &creeer_sim::trees::Standing| (t.base - spawn).length();
    thin.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let (t, tree) = w.standing(thin[k].id).expect("it stands");
    let from = (spawn - t.base).reject_from(up).normalize();
    super::trees_tests::stand(&mut w, ada, &t, from, 1.3);
    super::tools_items_tests::steel_axe(&mut w, ada);
    super::trees_tests::wait(&mut w, ada, 60);
    let over = (0..40).any(|_| {
        let blow = super::strike_aim_tests::strike_tree_command(&w, ada, &t, &tree, 0.9);
        w.apply(&blow, Some(ada)).expect("a blow");
        super::trees_tests::wait(&mut w, ada, 125);
        w.take_notes().iter().any(|(_, n)| n == "it goes over")
    });
    assert!(over, "never through");
    let id = super::trees_tests::falling_stem(&w, t.id);
    // Told where it is among its branches (half a metre too high, it was drawn and aimed at).
    let (at, turn) = w.piece_world_pose(id).expect("it is there");
    let i = w.index(id).expect("a body");
    let looks::Drawn::Solid { local_pos, .. } = w.drawn(i) else {
        panic!("no solid");
    };
    let told = w.world.bodies[i].structure.position[0] + turn * local_pos;
    assert!(local_pos.length() > 0.2, "a crown as light as that?");
    assert!((told - at).length() < 1e-9, "told {told}, is {at}");
    super::trees_tests::wait(&mut w, ada, 480);
    let (_, turn) = w.piece_world_pose(id).expect("it is there");
    (turn * DVec3::Z).angle_between(up).to_degrees()
}

/// (Two at the glade's rim: farther in among the others many a tree hangs up in its neighbours.)
#[test]
fn the_nearest_thin_trees_come_down_into_the_glade() {
    for k in 0..2 {
        let leans = cut_through_from_the_glade(k);
        assert!(leans > 60.0, "tree {k} hangs at {leans:.0} deg");
    }
}
