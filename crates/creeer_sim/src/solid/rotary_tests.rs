use super::*;

/// One brace turn on one auger contact aimed into the freshly exposed
/// bottom: rotary work tau*delta-theta rides the contact as energy_j.
fn auger_turn(
    slab: &mut SolidBody,
    law: &MatterLaw,
    hit: SolidHit,
    bit: crate::items::ContactProfile,
    e_j: f64,
) -> WorkOutcome {
    apply_contact(
        slab,
        law,
        hit,
        &Contact {
            aim_dir: (-hit.normal).normalize_or_zero(),
            edge_dir: DVec3::Y,
            impulse_n_s: 0.0,
            profile: bit,
            hardness_pa: 6.0e9,
            energy_j: e_j,
            friction: base()
                .friction("steel_s235", "spruce_c24")
                .expect("steel on seasoned spruce pair"),
        },
    )
    .expect("the auger bites seasoned spruce")
}

#[test]
fn rotary_progress() {
    // Hand boring played contact by contact through a 52 mm spruce slab.
    // Every contact is a real auger through the one contact-work entry
    // point, aimed at the freshly exposed bottom the previous contact left,
    // until the hole is open end to end. Depth is never prescribed: no cut
    // is built here and none is read; the law's own specific energy prices
    // every advance, bounds below from geometry (cylinder radius r through
    // t = 52 mm) and energy (pi*r^2*t*u_bore at the pack's u_bore).
    let t = 0.052;
    let r = 0.010;
    let slab0 = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(t / 2.0, 0.15, 0.15),
            surface: FaceSurface::Natural,
        },
        "spruce_c24",
        800.0,
        Some(DVec3::X),
    );
    let law = wood_law("spruce_c24");
    let bit = crate::items::ContactProfile::Auger {
        radius: r,
        pitch: 0.02,
    };
    let area = std::f64::consts::PI * r * r;
    // One contact's rotary work at the bit: the player turns the brace, the
    // contact receives tau*delta-theta as energy_j (ADR-0048: net drilling
    // energy at the bit). 34 J per contact prices a ~5 mm advance here.
    let e_turn = 34.0;
    let d_exp = e_turn / (area * law.u_bore).max(1.0);
    println!(
        "slab {t} m, bit r {r} m: u_bore {:.3e} J/m^3, adv {:.4} m",
        law.u_bore, d_exp
    );

    let entry = DVec3::new(0.6, 0.0, 0.0);
    let axis = DVec3::NEG_X;
    let face_x = t / 2.0;

    let mut slab = slab0.clone();
    let mut depths: Vec<f64> = Vec::new();
    let mut total_removed = 0.0;
    let mut turns = 0usize;
    while let Some(hit) = slab.raycast(entry, axis, 2.0) {
        assert!(
            hit.point.y.abs() < 1e-9 && hit.point.z.abs() < 1e-9,
            "the bore must stay on the slab's centre line"
        );
        let bottom = face_x - hit.point.x;
        depths.push(bottom);
        let before = slab.volume();
        let out = auger_turn(&mut slab, &law, hit, bit, e_turn);
        assert!(
            matches!(out.cut, SolidCut::Bore { .. }),
            "contact {turns} must plan a bore, got {:?}",
            out.cut
        );
        assert!(
            out.changed && out.removed_m3 > 0.0,
            "contact {turns} moved nothing"
        );
        // The inscribed 16-gon consists of 16 triangles at the bit axis.
        // Even a very thin remainder belongs to the slab until cut.
        let section = 8.0 * r * r * det::sin(std::f64::consts::TAU / 16.0);
        let expected = section * d_exp.min(t - bottom);
        assert!((out.removed_m3 - expected).abs() < 1e-12);
        assert!((before - slab.volume() - expected).abs() < 1e-12);
        total_removed += out.removed_m3;
        turns += 1;
        println!(
            "turn {turns}: bottom {bottom:.4} m, removed {:.3e} m^3",
            out.removed_m3
        );
        assert!(turns <= 40, "boring stalled before the hole opened");
    }
    assert!(turns > 0, "no contact bit at all");

    // Progressive depth: every contact deepened the hole, strictly, and
    // each full contact advanced by the law's own E/(pi r^2 u_bore).
    assert!(
        depths.windows(2).all(|w| w[1] > w[0]),
        "depth must progress contact by contact: {depths:?}"
    );
    for pair in depths.windows(2) {
        let adv = pair[1] - pair[0];
        assert!(
            (adv / d_exp - 1.0).abs() <= 0.10,
            "full-contact advance {adv} vs law {d_exp}"
        );
    }
    let last_bottom = *depths.last().expect("depths");
    assert!(last_bottom < t, "the hole opened before the last contact");
    let last_adv = t - last_bottom;
    assert!(
        last_adv <= d_exp * (1.0 + 1e-6) + 1e-9,
        "last advance {last_adv} past one contact's {d_exp}"
    );

    // Material loss: what came off is the cylinder the geometry says,
    // inside the 16-sided bore's own polygon band.
    let cyl = area * t;
    assert!(
        (total_removed / cyl - 1.0).abs() <= 0.07,
        "removed {total_removed} vs cylinder {cyl}"
    );
    println!("through in {turns} contacts: removed {total_removed:.3e} m^3");

    // Energy: boring the cylinder costs pi r^2 t u_bore at the bit; the
    // turns spent sit in [that, that plus one contact more].
    let e_needed = area * t * law.u_bore;
    let e_spent = turns as f64 * e_turn;
    assert!(
        e_spent >= e_needed * (1.0 - 1e-9),
        "spent {e_spent} J below the cylinder's {e_needed} J"
    );
    assert!(
        e_spent < e_needed + e_turn * (1.0 + 1e-9) + 1e-6,
        "spent {e_spent} J, more than one contact past {e_needed} J"
    );

    // Final open ray: end to end both ways along the bore's axis.
    assert!(
        slab.raycast(entry, axis, 2.0).is_none(),
        "entry side still blocked"
    );
    assert!(
        slab.raycast(DVec3::new(-0.6, 0.0, 0.0), DVec3::X, 2.0)
            .is_none(),
        "exit side still blocked"
    );
}
