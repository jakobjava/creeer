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
        let (tinder, bed) = (self.site.tinder, self.site.charcoal_bed);
        assert!(
            self.w.bodies_contact(tinder, bed),
            "it lies on the charcoal"
        );
    }
}

/// Flint, steel, tinder, charcoal: ten minutes after the first blow the heap burns by itself.
#[test]
fn the_player_lights_the_tinder_and_the_tinder_lights_the_charcoal() {
    let mut s = Smith::arrive();
    let bed = s.site.charcoal_bed;
    let kg = s.bulk(bed).mass;
    let blows = s.light_tinder();
    assert!(blows <= 4, "{blows} blows");
    s.lay_tinder_on_the_heap();
    println!("worst tick while her hands work {:.2} ms", s.worst_ms);
    s.wait(60.0);
    let early = s.bulk(bed).temperature;
    assert!(
        (310.0..700.0).contains(&early),
        "lit at one side: {early} K"
    );
    s.wait(540.0);
    let (hot, left) = (s.bulk(bed).temperature, s.bulk(bed).mass);
    println!("{blows} blows; {early:.0} K after 1 min, {hot:.0} K and {left:.3} kg after 10");
    assert!(hot > 950.0, "all of it glows: {hot} K");
    assert!(left < kg - 0.08, "it burns away: {left} of {kg} kg");
    assert!(
        s.w.solids.bodies[&s.site.tinder].mass() < 0.005,
        "the tinder is spent"
    );
}

/// The fire's own cost: a minute of the burning hearth, nobody touching it.
#[test]
fn tick_budget_holds_while_the_hearth_burns() {
    let mut s = Smith::arrive();
    s.light_tinder();
    s.lay_tinder_on_the_heap();
    s.wait(60.0);
    // The best of five windows: a busy machine spoils one, a dear tick all.
    let best = (0..5).map(|_| {
        s.worst_ms = 0.0;
        s.wait(12.0);
        s.worst_ms
    });
    let best = best.fold(f64::INFINITY, f64::min);
    println!("worst tick with the fire burning {best:.2} ms");
    assert!(best <= 5.0, "{best} ms");
}

/// What `id` holds.
fn inside(s: &Smith, id: EntityId) -> Vec<Item> {
    match &s.w.items.bodies[&id] {
        Item::Piece(_, inside) => inside.clone(),
        other => panic!("a vessel, not {other:?}"),
    }
}

/// What of it is molten, and all of it (kg).
fn melt(items: &[Item]) -> (f64, f64) {
    let share = |i: &Item| match i {
        Item::Bulk(b) => (b.mass * (1.0 - b.phase_fraction_solid), b.mass),
        _ => (0.0, 0.0),
    };
    (items.iter().map(share)).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1))
}

/// Cold hearth to a cast bar in one go, by hand and without bellows: tin into the pot, the fire
/// lit, the pot on the hearth against the coals, the melt poured, the bar lifted out.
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
    s.take(pot);
    let turn = s.square(0.0);
    let over = DVec3::new(-0.23, 0.30, 0.05);
    let coals = DVec3::new(-0.23, 0.09, 0.05);
    s.steer(&[DVec3::new(0.0, 0.45, -0.3), over, coals], turn, 1.0);
    s.put_down();
    let melted = (1..=60)
        .find(|_| {
            s.wait(15.0);
            melt(&inside(&s, pot)).0 > 1.35
        })
        .expect("the tin melts");
    let away = [
        DVec3::new(-0.23, 0.40, 0.0),
        DVec3::new(0.0, 0.45, -0.3),
        DVec3::new(0.45, 0.40, -0.2),
        DVec3::new(0.6672, 0.22, -0.06),
    ];
    s.wait(20.0);
    s.take(pot);
    s.steer(&away, turn, 0.6);
    let (still, all) = melt(&inside(&s, pot));
    assert!(
        still > 0.9 * all,
        "it stays molten on the way: {still} of {all} kg"
    );
    // Tip the pot over the mould before the pulses.
    let tilt_turn = creeer_math::glam::DQuat::from_xyzw(0.13468159379562084, -0.32110773854758107, -0.9324401993346928, -0.09646742041854156);
    {
        let held = s.w.carried(s.me).expect("pot held");
        let idx = s.w.index(held).expect("body");
        let centre = s.w.world.bodies[s.w.index(s.me).expect("ada")].structure.position[0];
        for _ in 0..60 {
            let pos = s.w.world.bodies[idx].structure.position[0];
            s.w.steer(
                s.me,
                &creeer_net::message::AvatarInput {
                    hold: Some(creeer_net::message::Hold {
                        offset: pos - centre,
                        turn: tilt_turn,
                        steady: false,
                    }),
                    ..creeer_net::message::AvatarInput::default()
                },
            );
            s.tick();
        }
    }
    // Y held down: a pulse each quarter second.
    let mut pulses = 0;
    {
        let centre = s.w.world.bodies[s.w.index(s.me).expect("ada")].structure.position[0];
        let held = s.w.carried(s.me).expect("pot held");
        let idx = s.w.index(held).expect("body");
        for _ in 0..5 {
            let pos = s.w.world.bodies[idx].structure.position[0];
            s.w.steer(s.me, &creeer_net::message::AvatarInput { hold: Some(creeer_net::message::Hold { offset: pos - centre, turn: tilt_turn, steady: false }), ..creeer_net::message::AvatarInput::default() });
            s.tick();
        }
    }
    loop {
        {
            let centre = s.w.world.bodies[s.w.index(s.me).expect("ada")].structure.position[0];
            let held = s.w.carried(s.me).expect("pot held");
            let idx = s.w.index(held).expect("body");
            for _ in 0..5 {
                let pos = s.w.world.bodies[idx].structure.position[0];
                s.w.steer(s.me, &creeer_net::message::AvatarInput { hold: Some(creeer_net::message::Hold { offset: pos - centre, turn: tilt_turn, steady: false }), ..creeer_net::message::AvatarInput::default() });
                s.tick();
            }
        }
        if !s.ask(&Command::Pour { target: mould }).is_ok() { break; }
        s.wait(0.25);
        pulses += 1;
        assert!(pulses < 200, "the pot empties");
    }
    let (_, poured) = melt(&inside(&s, mould));
    assert!(poured > 1.35, "{poured} kg in the mould");
    let before: Vec<EntityId> = s.w.solids.bodies.keys().copied().collect();
    let mut bar = None;
    let mut set_s = 0;
    while bar.is_none() {
        s.wait(1.0);
        set_s += 1;
        assert!(set_s <= 400, "the bar sets");
        bar = (s.w.solids.bodies.keys())
            .find(|id| !before.contains(id))
            .copied();
    }
    let bar = bar.expect("cast");
    println!(
        "tin molten {} s after the pot went on, {pulses} pulses, set in {set_s} s",
        15 * melted
    );
    assert!(set_s > 60, "no bar of this size sets in {set_s} s");
    s.put_down();
    s.take(bar);
    s.steer(
        &[DVec3::new(0.5, 0.5, -0.2), DVec3::new(0.0, 0.5, -0.4)],
        turn,
        1.0,
    );
    let apart = (s.local(bar) - s.local(mould)).length();
    assert!(apart > 0.3, "the bar comes out alone: {apart} m");
    let solid = &s.w.solids.bodies[&bar];
    assert_eq!(solid.material, "tin_white");
    assert!(solid.mass() > 1.35, "{} kg", solid.mass());
}
