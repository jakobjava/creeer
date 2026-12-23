//! The forge scene played by hand, step by step: after the staging, every change here is a
//! command a player sends or a steered hold (no pose set, nothing clamped, heated or loaded).

use super::forge_preview::ForgeSite;
use super::tests::world;
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_net::message::{AvatarInput, Command, Hold, Target};
use creeer_sim::items::{Bulk, Item};

#[path = "forge_play_tests2.rs"]
mod tests2;

/// The forge scene and the one player at it.
pub(super) struct Smith {
    pub(super) w: ServerWorld,
    pub(super) site: ForgeSite,
    pub(super) me: EntityId,
    /// The slowest tick since it was last cleared (ms).
    pub(super) worst_ms: f64,
}

impl Smith {
    pub(super) fn arrive() -> Self {
        let mut w = world();
        let site = w.prepare_forge_preview();
        let me = w.avatar_of("smith");
        let mut s = Self {
            w,
            site,
            me,
            worst_ms: 0.0,
        };
        s.wait(1.0);
        s
    }

    pub(super) fn tick(&mut self) {
        let t = std::time::Instant::now();
        self.w.step();
        self.worst_ms = self.worst_ms.max(t.elapsed().as_secs_f64() * 1e3);
    }

    /// Stands by, holding what is in hand as the hands carry it, `seconds`.
    pub(super) fn wait(&mut self, seconds: f64) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for _ in 0..(seconds / DT).round() as u32 {
            self.w.steer(self.me, &AvatarInput::default());
            self.tick();
        }
    }

    pub(super) fn at(&self, id: EntityId) -> DVec3 {
        self.w.pose(id).expect("it is a body").0
    }

    /// The crosshair on body `id`.
    pub(super) fn aim(&self, id: EntityId) -> Target {
        Target {
            body: Some(id),
            at: self.at(id),
            seen: self.w.tick as f64,
        }
    }

    pub(super) fn ask(&mut self, command: &Command) -> Result<(), String> {
        self.w.apply(command, Some(self.me))
    }

    /// Takes `id` in the hands.
    pub(super) fn take(&mut self, id: EntityId) {
        let target = self.aim(id);
        self.ask(&Command::Grab(target)).expect("it can be taken");
        self.wait(0.3);
        assert_eq!(self.w.carried(self.me), Some(id), "it is in hand");
    }

    /// The turn that keeps a thing square to the hearth, turned `about_up` (rad).
    pub(super) fn square(&self, about_up: f64) -> DQuat {
        let up = self.site.up();
        let q = DQuat::from_mat3(&DMat3::from_cols(self.site.east, up, self.site.north));
        (DQuat::from_axis_angle(up, about_up) * q).normalize()
    }

    /// Steers what is held through `way` (pad-local metres), `seconds` for each point.
    pub(super) fn steer(&mut self, way: &[DVec3], turn: DQuat, seconds: f64) {
        for p in way {
            let to = self.site.at(p.x, p.y, p.z);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            for _ in 0..(seconds / DT).round() as u32 {
                let hold = Hold {
                    offset: to - self.at(self.me),
                    turn,
                    steady: false,
                };
                self.w.steer(
                    self.me,
                    &AvatarInput {
                        hold: Some(hold),
                        ..AvatarInput::default()
                    },
                );
                self.tick();
            }
        }
    }

    /// Lets go and lets it settle.
    pub(super) fn put_down(&mut self) {
        self.ask(&Command::Drop).expect("let go");
        self.wait(0.5);
    }

    /// Where `id` is on the pad (m: east, up, north of its middle).
    pub(super) fn local(&self, id: EntityId) -> DVec3 {
        let d = self.at(id) - self.site.ground;
        DVec3::new(
            d.dot(self.site.east),
            d.dot(self.site.up()),
            d.dot(self.site.north),
        )
    }

    /// One blow at `id` with what is in hand, waited out; what refused it if it never began.
    pub(super) fn blow(&mut self, id: EntityId) -> Result<(), String> {
        let mut why = String::new();
        for _ in 0..180 {
            let command = Command::Strike {
                target: self.aim(id),
                started: self.w.tick as f64,
            };
            match self.ask(&command) {
                Ok(()) => {
                    self.wait(1.5);
                    return Ok(());
                }
                Err(e) => why = e,
            }
            self.wait(DT);
        }
        Err(why)
    }

    pub(super) fn bulk(&self, id: EntityId) -> Bulk {
        match &self.w.items.bodies[&id] {
            Item::Bulk(b) => b.clone(),
            other => panic!("loose matter, not {other:?}"),
        }
    }

    pub(super) fn tinder_caught(&self) -> bool {
        self.w
            .embers
            .get(&self.site.tinder)
            .is_some_and(|e| e.caught)
    }

    /// Lays the chert on the tinder against the back wall and strikes it with the steel until
    /// the tinder glows: the blows it took.
    pub(super) fn light_tinder(&mut self) -> usize {
        let (flint, steel) = (self.site.flint_cobble, self.site.striker);
        self.take(flint);
        let turn = self.square(0.0);
        self.steer(
            &[DVec3::new(0.2, 0.25, 0.1), DVec3::new(0.2, 0.09, 0.262)],
            turn,
            1.0,
        );
        self.put_down();
        self.take(steel);
        for blow in 1..=8 {
            self.blow(flint).expect("the blow begins");
            if self.tinder_caught() {
                return blow;
            }
        }
        panic!("never caught; the chert is at {:?}", self.local(flint));
    }

    /// Puts the steel down in front of the hearth and lays the glowing tinder on the slope of
    /// the charcoal: a blow may have slid it off.
    pub(super) fn lay_tinder_on_the_heap(&mut self) {
        let turn = self.square(0.0);
        self.steer(&[DVec3::new(0.1, 0.3, -0.45)], turn, 1.0);
        self.put_down();
        self.take(self.site.tinder);
        self.steer(
            &[DVec3::new(0.2, 0.3, 0.0), DVec3::new(0.19, 0.08, 0.05)],
            turn,
            1.0,
        );
        self.put_down();
        self.wait(1.0);
        println!(
            "tinder at {:?}, bed {:?}, touching {}",
            self.local(self.site.tinder),
            self.local(self.site.charcoal_bed),
            self.w.bodies_contact(self.site.tinder, self.site.charcoal_bed)
        );
    }
}

#[test]
fn step_1_the_player_lights_the_tinder_and_it_lights_the_charcoal() {
    let mut s = Smith::arrive();
    let bed = s.site.charcoal_bed;
    let blows = s.light_tinder();
    println!("tinder caught in {blows} blows");
    s.lay_tinder_on_the_heap();
    let kg0 = s.bulk(bed).mass;
    for minute in 0..20 {
        s.wait(30.0);
        let t = s.w.solids.bodies.get(&s.site.tinder);
        println!(
            "{:4} s: tinder {:?}, bed {:.0} K {:.4} kg, sites {}",
            30 * (minute + 1),
            t.map(|t| (t.heat.surface_k, t.mass())),
            s.bulk(bed).temperature,
            s.bulk(bed).mass,
            s.w.hot.entries.len()
        );
        println!("  worst tick {:.2} ms", std::mem::take(&mut s.worst_ms));
        if let Some(e) = s.w.hot.entries.first() {
            let t: Vec<i64> = (e.site.hearth.lumps.iter())
                .map(|h| h.lump.temperature_k() as i64)
                .collect();
            println!("  air {:.0} L/min gas {:.0} K, lumps {t:?}", e.site.inflow_m3_s() * 6e4, e.site.hearth_gas_temperature_k());
        }
    }
    assert!(s.bulk(bed).temperature > 750.0, "the charcoal burns");
    assert!(s.bulk(bed).mass < kg0 - 0.02, "it burns away");
}

/// What `id` holds.
fn inside(s: &Smith, id: EntityId) -> Vec<Item> {
    match &s.w.items.bodies[&id] {
        Item::Piece(_, inside) => inside.clone(),
        other => panic!("a vessel, not {other:?}"),
    }
}

fn molten(items: &[Item]) -> f64 {
    let share = |b: &Bulk| b.mass * (1.0 - b.phase_fraction_solid);
    (items.iter())
        .map(|i| if let Item::Bulk(b) = i { share(b) } else { 0.0 })
        .sum()
}

/// Cold hearth to a cast bar, in one go, by hand and without bellows.
#[test]
fn the_player_casts_a_tin_bar_from_a_cold_hearth() {
    let mut s = Smith::arrive();
    let (pot, mould) = (s.site.crucible, s.site.bar_mould);
    for ingot in s.site.tin_ingots {
        s.take(ingot);
        let target = s.aim(pot);
        s.ask(&Command::PutIn(target)).expect("the ingot fits");
        s.wait(0.5);
    }
    s.light_tinder();
    s.lay_tinder_on_the_heap();
    println!("steel at {:?}", s.local(s.site.striker));
    s.take(pot);
    let turn = s.square(0.0);
    s.steer(
        &[
            DVec3::new(0.0, 0.45, -0.3),
            DVec3::new(-0.23, 0.30, 0.05),
            DVec3::new(-0.23, 0.09, 0.05),
        ],
        turn,
        1.0,
    );
    s.put_down();
    println!("pot at {:?}", s.local(pot));
    let mut melted = None;
    for k in 1..=60 {
        s.wait(15.0);
        let held = inside(&s, pot);
        let bed = s.bulk(s.site.charcoal_bed);
        println!(
            "{:4} s: bed {:.0} K {:.3} kg, pot {:.2} kg molten {:?}",
            15 * k,
            bed.temperature,
            bed.mass,
            molten(&held),
            held.iter()
                .map(|i| if let Item::Bulk(b) = i {
                    b.temperature
                } else {
                    0.0
                })
                .collect::<Vec<_>>()
        );
        if molten(&held) > 1.35 {
            melted = Some(15 * k);
            break;
        }
    }
    let melted = melted.expect("the tin melts");
    s.wait(20.0);
    s.take(pot);
    s.steer(
        &[
            DVec3::new(-0.23, 0.40, 0.0),
            DVec3::new(0.0, 0.45, -0.3),
            DVec3::new(0.45, 0.40, -0.2),
            DVec3::new(0.56, 0.22, -0.04),
        ],
        turn,
        0.6,
    );
    let mut pours = 0;
    while let Ok(()) = s.ask(&Command::Pour { target: mould }) {
        s.wait(0.25);
        pours += 1;
        assert!(pours < 200, "the pot empties");
    }
    println!(
        "melted in {melted} s, {pours} pours, left {:?}",
        inside(&s, pot)
    );
    println!("mould {:?}", inside(&s, mould));
    let before: Vec<EntityId> = s.w.solids.bodies.keys().copied().collect();
    let mut bar = None;
    for k in 1..=300 {
        s.wait(1.0);
        bar = (s.w.solids.bodies.keys())
            .find(|id| !before.contains(id))
            .copied();
        if bar.is_some() {
            println!("cast after {k} s");
            break;
        }
    }
    let bar = bar.expect("the bar is cast");
    println!("bar at {:?}, mould at {:?}", s.local(bar), s.local(mould));
    s.put_down();
    s.wait(2.0);
    println!("bar at {:?}, mould at {:?}", s.local(bar), s.local(mould));
    s.take(bar);
    s.steer(
        &[DVec3::new(0.5, 0.5, -0.2), DVec3::new(0.0, 0.5, -0.4)],
        turn,
        1.0,
    );
    println!("bar at {:?}, mould at {:?}", s.local(bar), s.local(mould));
    assert!(
        (s.local(bar) - s.local(mould)).length() > 0.3,
        "the bar comes out alone"
    );
    let solid = &s.w.solids.bodies[&bar];
    println!("bar {} {:.3} kg", solid.material, solid.mass());
    assert!(solid.mass() > 1.2);
}
