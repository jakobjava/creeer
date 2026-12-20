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
        
        self.world.step();
        
        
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
        
        let __mid = std::time::Instant::now();
        let __a = std::time::Instant::now();
        self.chambers_after();
        self.chambers_reservoir_after();
        
        let __a = std::time::Instant::now();
        let scope = profile::scope("people");
        self.people_after(&pushes);
        drop(scope);
        let scope = profile::scope("surroundings");
        self.surroundings.settle(&mut self.world, DT);
        drop(scope);
        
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
        
        let __a = std::time::Instant::now();
        self.blows_fall();
        
        let __a = std::time::Instant::now();
        self.fastenings_due();
        
        let __a = std::time::Instant::now();
        self.tell_grips();
        
        let __a = std::time::Instant::now();
        self.watch_failures();
        
        
        let __ca = std::time::Instant::now();
        self.come_apart();
        
        let __post = std::time::Instant::now();
        self.lay_resting();
        let scope = profile::scope("trees");
        self.trees_after_step();
        drop(scope);
        let _scope = profile::scope("ageing");
        self.age_after_step();
        
    }
}
