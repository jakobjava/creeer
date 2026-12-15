//! S7 round 1 (blocker 2): the hot dent keys only on temperature +
//! resolved hot data — a grained solid with a hot-flow entry dents and
//! consolidates under a blunt blow (never the wedge gate), and a soft
//! head dents hot metal (hardness judged against flow stress) while
//! the identical setup cold still refuses/chips exactly as before.

use super::*;
use crate::items::ContactProfile;
use crate::items::kit::Densities;
use crate::solid::{FaceSurface, SolidBase};
use creeer_math::glam::DVec3;

fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

fn bloom(temp_k: f64, grain: Option<DVec3>) -> SolidBody {
    let d = base();
    let shares = vec![
        ("iron_bloom".to_owned(), 0.85),
        ("slag_fayalite".to_owned(), 0.15),
    ];
    let inv: f64 = shares
        .iter()
        .map(|(n, f)| f / d.of(n).expect("constituent density"))
        .sum();
    let mut s = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.10, 0.07, 0.07),
            surface: FaceSurface::Natural,
        },
        "iron_bloom",
        0.70 / inv,
        grain,
    );
    s.alloy = shares;
    s.heat = crate::heat_state::SolidHeat::uniform(temp_k);
    s
}

fn blow(solid: &mut SolidBody, hardness_pa: f64) -> Result<WorkOutcome, &'static str> {
    let d = base();
    let law = d.law_for_solid(solid).expect("law resolves");
    let hot = d.hot_for_solid(solid);
    let hit = solid
        .raycast(DVec3::new(0.0, 0.0, 0.5), DVec3::NEG_Z, 2.0)
        .expect("top hit");
    let c = Contact {
        profile: ContactProfile::Blunt { tip_radius: 0.05 },
        hardness_pa,
        friction: d.friction_for_solid("steel_hardened", solid).unwrap_or(0.0),
        aim_dir: DVec3::NEG_Z,
        edge_dir: DVec3::X,
        energy_j: 120.0,
        impulse_n_s: 0.0,
    };
    apply_contact_hot(solid, &law, hot.as_ref(), hit, &c)
}

#[test]
fn a_grained_hot_solid_dents_and_consolidates_under_a_blunt_blow() {
    let mut solid = bloom(1150.0 + 273.15, Some(DVec3::Z));
    let db = solid.density;
    let out = blow(&mut solid, 6.0e9).expect("hot grained bloom dents, never the wedge gate");
    assert!(
        matches!(
            out.cut,
            SolidCut::Plane {
                surface: FaceSurface::Natural,
                ..
            }
        ),
        "dent cut: {:?}",
        out.cut
    );
    assert!(out.reshaped, "compaction reshaped the grained solid");
    assert!(!out.shed.is_empty(), "slag shed: {:?}", out.shed);
    assert!(
        solid.density > db,
        "consolidated: {} -> {}",
        db,
        solid.density
    );
}

#[test]
fn a_soft_head_dents_hot_metal_but_is_refused_cold() {
    // A wooden mallet head (~35 MPa): above the knee the resistance it
    // meets is the flow stress (~21 MPa at 1150 C), so it forges; cold,
    // the sound-hardness chip gate refuses it exactly as today.
    let mut hot = bloom(1150.0 + 273.15, None);
    let out = blow(&mut hot, 35.0e6).expect("soft head dents hot metal");
    assert!(
        out.reshaped && !out.shed.is_empty(),
        "soft-headed hot blow consolidates"
    );
    let mut cold = bloom(200.0 + 273.15, None);
    let refused = blow(&mut cold, 35.0e6);
    assert!(
        refused.is_err(),
        "identical soft head cold refuses as today, got {refused:?}"
    );
}
