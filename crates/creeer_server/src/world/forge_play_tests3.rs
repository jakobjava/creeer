use super::Smith;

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
