//! Built-in starter 2D [`Folio`] drawings matching `data/kit.ron` timber sizes (G3.0, ADR-0044).

use crate::draft::{Folio, Guide, PlannedMember, Sheet, SheetPlane};

impl Folio {
    /// Built-in starter Folio: a 3 m footbridge matching `data/kit.ron` timber sizes (`Left Side`,
    /// `Right Side`, and `Deck Plan`).
    pub fn starter_footbridge() -> Self {
        let side = |name: &str, z_off: f64| {
            let mut s = Sheet::new(name, SheetPlane::Side, z_off);
            s.guides.push(Guide::Line {
                a: [-1.5, 0.0],
                b: [1.5, 0.0],
            });
            // Main 3.0 m stringer (150 mm tall × 75 mm thick, on edge).
            s.members.push(PlannedMember {
                start: [-1.5, 0.075],
                end: [1.5, 0.075],
                width: 0.15,
                thickness: 0.075,
                part_name: Some("stringer".into()),
                on_edge: true,
            });
            // Two 1.3 m handrail posts near the ends.
            for x in [-1.1, 1.1] {
                s.members.push(PlannedMember {
                    start: [x, 0.0],
                    end: [x, 1.3],
                    width: 0.10,
                    thickness: 0.075,
                    part_name: Some("handrail post".into()),
                    on_edge: false,
                });
            }
            // Top 3.0 m handrail along the posts.
            s.members.push(PlannedMember {
                start: [-1.5, 1.15],
                end: [1.5, 1.15],
                width: 0.075,
                thickness: 0.05,
                part_name: Some("handrail".into()),
                on_edge: true,
            });
            // Diagonal braces from posts down to stringer.
            s.members.push(PlannedMember {
                start: [-1.1, 0.85],
                end: [-0.35, 0.15],
                width: 0.10,
                thickness: 0.038,
                part_name: Some("brace".into()),
                on_edge: false,
            });
            s.members.push(PlannedMember {
                start: [1.1, 0.85],
                end: [0.35, 0.15],
                width: 0.10,
                thickness: 0.038,
                part_name: Some("brace".into()),
                on_edge: false,
            });
            s
        };

        let mut deck = Sheet::new("Deck Plan", SheetPlane::Top, 0.175);
        for i in 0..11 {
            let x = -1.25 + f64::from(i) * 0.25;
            deck.members.push(PlannedMember {
                start: [x, -0.5625],
                end: [x, 0.5625],
                width: 0.15,
                thickness: 0.05,
                part_name: Some("deck board".into()),
                on_edge: false,
            });
        }

        Self {
            name: "Footbridge".into(),
            sheets: vec![side("Left Side", -0.45), side("Right Side", 0.45), deck],
        }
    }

    /// Built-in starter Folio for G3.1 phase 2: a nailed workbench (top slabs with dog-hole
    /// gaps at 0.90 m, bearers, legs, stretchers and a front hook batten; `bench.rs`).
    pub fn starter_bench() -> Self {
        crate::bench::folio()
    }

    /// Built-in starter Folio for G3.1: a timber A-frame windmill & winch gantry tower
    /// (`Front Frame`, `Rear Frame`, `Top Crossbeams`).
    pub fn starter_windmill_tower() -> Self {
        let a_frame = |name: &str, z_off: f64| {
            let mut s = Sheet::new(name, SheetPlane::Side, z_off);
            s.guides.push(Guide::Line {
                a: [-1.2, 0.0],
                b: [1.2, 0.0],
            });
            s.guides.push(Guide::Circle {
                centre: [0.0, 2.75],
                radius: 1.6,
            });
            // Base sill (2.4 m).
            s.members.push(PlannedMember {
                start: [-1.2, 0.075],
                end: [1.2, 0.075],
                width: 0.15,
                thickness: 0.15,
                part_name: Some("sill".into()),
                on_edge: true,
            });
            // Two leaning A-frame legs (3.0 m stringers).
            s.members.push(PlannedMember {
                start: [-1.05, 0.15],
                end: [-0.20, 2.95],
                width: 0.15,
                thickness: 0.075,
                part_name: Some("stringer".into()),
                on_edge: true,
            });
            s.members.push(PlannedMember {
                start: [1.05, 0.15],
                end: [0.20, 2.95],
                width: 0.15,
                thickness: 0.075,
                part_name: Some("stringer".into()),
                on_edge: true,
            });
            // Lower winch shelf & upper rotor bearing beam.
            for (y, half) in [(1.25, 0.72), (2.75, 0.35)] {
                s.members.push(PlannedMember {
                    start: [-half, y],
                    end: [half, y],
                    width: 0.10,
                    thickness: 0.075,
                    part_name: Some("handrail post".into()),
                    on_edge: true,
                });
            }
            s
        };
        let mut cross = Sheet::new("Top Beams", SheetPlane::Top, 2.75);
        for x in [-0.25, 0.25] {
            cross.members.push(PlannedMember {
                start: [x, -0.55],
                end: [x, 0.55],
                width: 0.10,
                thickness: 0.075,
                part_name: Some("deck board".into()),
                on_edge: false,
            });
        }
        Self {
            name: "Windmill & Winch".into(),
            sheets: vec![
                a_frame("Front A-Frame", -0.45),
                a_frame("Rear A-Frame", 0.45),
                cross,
            ],
        }
    }
}
