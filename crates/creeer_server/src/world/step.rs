//! The world's step (`ServerWorld::step`): machines, surroundings, people and carrying about
//! the physics' step, then what follows from it: blows, fastenings (G2.3), trees and ageing.

use super::*;

impl ServerWorld {
    /// One step.
    pub fn step(&mut self) {
        let __tot = std::time::Instant::now();
        let scope = profile::scope("machines");
        self.tick_machines();
        drop(scope);
        let scope = profile::scope("surroundings");
        self.surroundings.push(&mut self.world);
        drop(scope);
        self.people_before();
        self.carry_before();
        self.chambers_before();
        self.mech_before();
        let __pre = std::time::Instant::now();
        let __ph = std::time::Instant::now();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg pre {:.3} ms", __pre.elapsed().as_secs_f64()*1000.0); }
        self.world.step();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg physics {:.3} ms", __ph.elapsed().as_secs_f64()*1000.0); }
        if std::env::var("DRAGSEG").is_ok() {
            let __slots = creeer_physics::profile::take();
            for ((s, n), &v) in creeer_physics::profile::NAMES.iter().zip(__slots.iter()) {
                if v > 0 { eprintln!("slot {} = {}", n, v); }
            }
        }
        self.book_friction_heat();
        // (Elements the step appended by splitting a compressed member take their wood
        // before anything reads the records this tick.)
        self.sync_woods();
        // (What the legs pushed with, for the people's injuries: before their struts come off.)
        let pushes = self.world.strut_pushes();
        character::release(&mut self.world, &mut self.reactions);
        self.mech_after();
        self.carry_after();
        let __dr = std::time::Instant::now();
        self.drag_strokes();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg drag_strokes {:.3} ms", __dr.elapsed().as_secs_f64()*1000.0); }
        let __mid = std::time::Instant::now();
        let __a = std::time::Instant::now();
        self.chambers_after();
        self.chambers_reservoir_after();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg mid_chambers {:.3}", __a.elapsed().as_secs_f64()*1000.0); }
        let __a = std::time::Instant::now();
        let scope = profile::scope("people");
        self.people_after(&pushes);
        drop(scope);
        let scope = profile::scope("surroundings");
        self.surroundings.settle(&mut self.world, DT);
        drop(scope);
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg mid_people {:.3}", __a.elapsed().as_secs_f64()*1000.0); }
        self.tick += 1;
        let __a = std::time::Instant::now();
        // Hot sites step at 10 Hz beside the tick (ADR-0016 multi-rate:
        // every sixth 60 Hz tick, the same 0.1 s island the research
        // budgets). Cold sites return at once (sleep rule in hot_site.rs).
        if self.tick.is_multiple_of(6) {
            let scope = profile::scope("hot sites");
            self.hot_sites_step(hot_site::HOT_DT_S);
            self.enclosure_live_step(hot_site::HOT_DT_S);
            self.hot_casts_step(hot_site::HOT_DT_S);
            drop(scope);
        }
        let scope = profile::scope("history");
        self.remember();
        drop(scope);
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg mid_hot {:.3}", __a.elapsed().as_secs_f64()*1000.0); }
        let __a = std::time::Instant::now();
        self.blows_fall();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg mid_blows {:.3}", __a.elapsed().as_secs_f64()*1000.0); }
        let __a = std::time::Instant::now();
        self.fastenings_due();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg mid_fast {:.3}", __a.elapsed().as_secs_f64()*1000.0); }
        let __a = std::time::Instant::now();
        self.tell_grips();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg mid_grips {:.3}", __a.elapsed().as_secs_f64()*1000.0); }
        let __a = std::time::Instant::now();
        self.watch_failures();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg mid_watch {:.3}", __a.elapsed().as_secs_f64()*1000.0); }
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg mid {:.3} ms", __mid.elapsed().as_secs_f64()*1000.0); }
        let __ca = std::time::Instant::now();
        self.come_apart();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg come_apart {:.3} ms", __ca.elapsed().as_secs_f64()*1000.0); }
        let __post = std::time::Instant::now();
        self.lay_resting();
        let scope = profile::scope("trees");
        self.trees_after_step();
        drop(scope);
        let _scope = profile::scope("ageing");
        self.age_after_step();
        if std::env::var("DRAGSEG").is_ok() { eprintln!("seg post {:.3} ms tot={:.3}", __post.elapsed().as_secs_f64()*1000.0, __tot.elapsed().as_secs_f64()*1000.0); }
    }
}
