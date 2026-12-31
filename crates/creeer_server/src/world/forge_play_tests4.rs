use super::Smith;
use super::*;

impl Smith {
    /// Tips what is in hand over `under` as a player does with the key held, until nothing more
    /// runs; for how long something ran (s).
    pub(super) fn tip_over(&mut self, pot: EntityId, under: EntityId) -> f64 {
        let up = self.site.up();
        let half = super::item_bodies::piece_half(match &self.w.items.bodies[&under] {
            Item::Piece(p, _) => p.form,
            other => panic!("a vessel, not {other:?}"),
        });
        let place = self.at(under) + up * half.y;
        let corners: Vec<DVec3> = (0..8)
            .map(|k| {
                let s = |b: i32| if k & b == 0 { -0.5 } else { 0.5 };
                let Item::Piece(p, _) = &self.w.items.bodies[&pot] else {
                    panic!("a vessel");
                };
                super::item_bodies::piece_half(p.form) * 2.0 * DVec3::new(s(1), s(2), s(4))
            })
            .collect();
        let (upright, side) = (self.square(0.0), -self.site.east);
        let mut ran = 0;
        for k in 0..60 * 12 {
            let tilt = (f64::from(k - 40) * 0.6 * DT).clamp(0.0, 2.1);
            let (to, turn) =
                crate::client::tipped(&corners, upright, (place, up), side, tilt).expect("tipped");
            let hold = Some(Hold {
                offset: to - self.at(self.me),
                turn,
                steady: false,
                lays: true,
            });
            let input = AvatarInput {
                hold,
                ..AvatarInput::default()
            };
            self.w.steer(self.me, &input);
            self.tick();
            ran += u32::from(!self.w.streams().is_empty());
        }
        f64::from(ran) * DT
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

/// What is set down on the coals stays there: the pot on their level top, wherever on it.
#[test]
fn a_pot_set_down_on_the_coals_stands_on_them() {
    for (east, north) in [
        (0.0, 0.05),
        (0.03, 0.05),
        (0.0, 0.01),
        (0.09, 0.05),
        (0.0, -0.05),
    ] {
        let mut s = Smith::arrive();
        s.take(s.site.crucible);
        let turn = s.square(0.0);
        s.steer(
            &[DVec3::new(east, 0.40, north), DVec3::new(east, 0.17, north)],
            turn,
            1.0,
        );
        s.put_down();
        s.wait(20.0);
        let pot = s.site.crucible;
        let (_, q) = s.w.pose(pot).expect("there");
        let level = (q * DVec3::Y).dot(s.site.up());
        let at = s.local(pot);
        let off = creeer_math::det::hypot(at.x - east, at.z - north);
        assert!(
            level > 0.97,
            "set at {east}, {north}: level {level:.3}, at {at:.3}"
        );
        assert!(off < 0.03, "set at {east}, {north}: now at {at:.3}");
        assert!(
            at.y > 0.08,
            "set at {east}, {north}: beside the heap, at {at:.3}"
        );
    }
}

/// The hearth's floor is not taken from under its walls and its coals by a hand that missed.
#[test]
fn the_floor_does_not_come_up_from_under_the_fire() {
    let mut s = Smith::arrive();
    let floor = s.site.hearth_floor;
    let at = s.site.at(0.1, 0.05, -0.28);
    let i = s.w.index(floor).expect("the floor");
    let said = s.w.take_hold(s.me, (i, 0), at).expect_err("held down");
    assert!(said.contains("too heavy"), "{said}");
}

/// Tin in a pot stood on top of the coals melts, as it is told to be done at the forge; held over
/// them it is no part of the fire.
#[test]
fn a_pot_stood_on_top_of_the_coals_melts_its_tin() {
    let mut s = Smith::arrive();
    let (pot, bed) = (s.site.crucible, s.site.charcoal_bed);
    for ingot in s.site.tin_ingots {
        s.take(ingot);
        let target = s.aim(pot);
        s.ask(&Command::PutIn(target)).expect("the ingot fits");
        s.wait(0.5);
    }
    // (Alight all through already: how it is lit is `the_player_lights_…`'s.)
    let Some(Item::Bulk(b)) = s.w.items.bodies.get_mut(&bed) else {
        panic!("the coals");
    };
    b.temperature = 1150.0;
    s.take(pot);
    let turn = s.square(0.0);
    let middle = s.local(bed);
    let over = DVec3::new(middle.x, middle.y + 0.25, middle.z);
    s.steer(&[DVec3::new(0.0, 0.45, -0.3), over], turn, 1.0);
    s.wait(5.0);
    let hot = |s: &Smith| {
        let item = &s.w.items.bodies[&pot];
        s.w.hollow_look(item).expect("a vessel").kelvin
    };
    assert!(hot(&s) < 300.0, "held over it: {} K", hot(&s));
    s.steer(&[over - DVec3::Y * 0.13], turn, 1.0);
    s.put_down();
    assert!(s.w.bodies_contact(pot, bed), "it stands on the coals");
    assert!(s.local(pot).y - 0.045 > 0.075, "on top: {}", s.local(pot));
    let molten = (1..=40).find(|_| {
        s.wait(5.0);
        let (melted, all) = super::melt(&super::inside(&s, pot));
        melted > 0.95 * all
    });
    println!("molten {:?} s after, {} K", molten.map(|k| 5 * k), hot(&s));
    assert!(molten.is_some(), "{} K after 200 s", hot(&s));
}
