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
}
