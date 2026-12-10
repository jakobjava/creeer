//! First-person frames of building (G2.10, ADR-0036's first-person placing), for reviewing
//! what the player sees: `creeer_client --planet <post|rail|reach|carry|jig|jigback> <file.png>`.
//!
//! - `post`: a post from the creative kit taken, stood up (R) and aimed at a hole dug 1.5 m
//!   before the player: held over it, let down to its floor;
//! - `rail`: a rail taken and aimed at a squared sill's top 1.5 m before the player: laid on it;
//! - `reach`: a stick just taken from the ground before the player, looked at where it lies
//!   a breath after the grab (the hands closing on it there, before it lifts);
//! - `carry`: the same stick carried at the chest, looking level ahead;
//! - `jig`: a stringer carried to its staked starter-folio slot, guided in by the outline
//!   (`jigback`: the same from behind, the body and arms seen in third person).
//!
//! As the game plays them: the hold placed each step as `holding.rs` places it (the crosshair
//! where the camera looks), the player's own body not drawn.

use crate::planet_view::PlanetView;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{Command, Target};
use creeer_render::Camera;
use creeer_terrain::edits::{Brush, Edit};
use std::time::{Duration, Instant};

/// The views this module takes.
pub(crate) const VIEWS: [&str; 6] = ["post", "rail", "reach", "carry", "jig", "jigback"];

/// How long the hands are given to bring what they hold where it is aimed (s).
const SETTLE: f64 = 6.0;

/// The kit's item named `name` (its index, as `Command::Kit` takes it).
fn kit_item(name: &str) -> Result<u8, String> {
    let data = creeer_data::Data::base();
    let kit = creeer_sim::items::kit::kit(&data)?;
    let k = (kit.iter().position(|k| k.name == name)).ok_or(format!("no {name} in the kit"))?;
    u8::try_from(k).map_err(|e| e.to_string())
}

/// The camera at the player's eyes (as the game puts it in first person) looking at `target`.
fn looking_at(view: &PlanetView, target: DVec3) -> Option<Camera> {
    let me = view.session.connection.avatar()?.position;
    let eye = creeer_sim::reach::eye(me, me.normalize());
    Some(crate::planet_camera::place(eye, (target - eye).normalize()))
}

/// Runs the game `seconds`, looking at `target` from the eyes and placing what the hands hold
/// each step as the game does. Returns the camera last looked from.
pub(crate) fn hold(view: &mut PlanetView, target: DVec3, seconds: f64) -> Result<Camera, String> {
    let step = Duration::from_millis(10);
    let mut left = seconds;
    loop {
        let camera = looking_at(view, target).ok_or("no avatar")?;
        if left <= 0.0 {
            return Ok(camera);
        }
        if let Some((origin, _)) = view.session.connection.hold_origin() {
            view.holding.set_distance((target - origin).length());
        }
        view.holding.update(&camera, &mut view.session.connection);
        view.session
            .update(step.as_secs_f64(), (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(step);
        left -= step.as_secs_f64();
    }
}

/// The camera of view `name` (one of [`VIEWS`]), the scene built and played to it.
///
/// # Errors
/// If the player has not come, or what is placed cannot be taken.
pub(crate) fn camera(view: &mut PlanetView, name: &str) -> Result<Camera, String> {
    play(view, 2.0)?;
    let me = (view.session.connection.avatar())
        .ok_or("no avatar")?
        .position;
    let up = me.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let terrain = std::sync::Arc::clone(&view.terrain);
    let ground =
        |p: DVec3| p.normalize() * (terrain.planet().datum.radius(p) + terrain.surface_height(p));
    let aimed_at = ground(me + east * 1.5);
    // `jig`/`jigback`: stake the starter footbridge on the ground east of the player;
    // its stringer slot rests on the ground there.
    let jig_slot = if matches!(name, "jig" | "jigback") {
        let origin_pos = ground(me + east * 1.7);
        let origin = creeer_math::Frame64::new(
            origin_pos,
            DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(
                east,
                up,
                east.cross(up),
            ))
            .normalize(),
        );
        view.draft.pad.folio = creeer_building::draft::Folio::starter_footbridge();
        view.draft.staked = Some(crate::draft_site::StakedFolio {
            origin,
            active_sheet: Some(0),
            snapping: true,
        });
        Some(view.draft.pad.folio.world_slots(origin, Some(0))[0].clone())
    } else {
        None
    };
    let (item, lying) = if name == "post" {
        view.session.edit(Edit::Dig(Brush::Capsule {
            a: aimed_at,
            b: aimed_at - up * 0.6,
            radius: 0.15,
        }));
        ("post", false)
    } else if name == "rail" {
        let sill = kit_item("sill")?;
        view.send(Command::Kit {
            item: sill,
            at: aimed_at + up * 0.2,
        });
        ("rail", true)
    } else if matches!(name, "jig" | "jigback") {
        ("stringer", true)
    } else {
        // `reach`/`carry`: a stick taken from the ground before the player.
        ("stick", true)
    };
    // The part to take, a metre north lying (the pickup moments closer, within a
    // stoop's reach of the hands), lying.
    let out = if matches!(name, "reach" | "carry") {
        0.55
    } else {
        1.0
    };
    let at = ground(me + north * out) + up * 0.15;
    view.send(Command::Kit {
        item: kit_item(item)?,
        at,
    });
    play(view, 1.5)?;
    let c = &view.session.connection;
    // Where it lies as drawn: the body nearest where it was dropped (it falls and rolls).
    let own = c.welcome.as_ref().map(|w| w.avatar);
    let lies = (c.poses().into_iter())
        .filter(|(id, _)| Some(*id) != own)
        .map(|(_, p)| p.position)
        .min_by(|a, b| (*a - at).length().total_cmp(&(*b - at).length()))
        .ok_or("the part is not there")?;
    let taken = (c.aim(lies + up * 2.0, -up, 3.0)).ok_or("the part is not there")?;
    // Taken with the click's prediction (as `grab_or_drop` records it): the reach
    // begins at once, before the server's word arrives.
    view.holding.predict_grab(taken.body, None);
    view.send(Command::Grab(Target {
        body: taken.body,
        at: taken.point,
        seen: taken.seen,
    }));
    play(view, 0.5)?;
    // Looking at where it goes: on the sill's top, or the hole's mouth. For the pickup
    // moments: `reach` keeps looking at the stick where it lies a breath after the
    // grab (the hands closing on it there); `carry` looks level ahead, the stick
    // lifted to the chest carry.
    let eye = creeer_sim::reach::eye(me, up);
    let target = if name == "reach" {
        lies
    } else if name == "carry" {
        // The chest carry point: a comfortable bent-elbow distance ahead-below the eyes.
        eye + north * 0.55 - up * 0.45
    } else if lying {
        aimed_at + up * 0.15
    } else {
        aimed_at
    };
    let settle = match name {
        "reach" => 0.12,
        "carry" => 1.5,
        _ => SETTLE,
    };
    hold(view, target, 0.1)?;
    if !view.holding.holding() {
        let c = &view.session.connection;
        let told = (c.refused.as_ref().map(|r| r.0.clone()), taken.body);
        return Err(format!("the part was not taken: {told:?}"));
    }
    if !lying {
        view.holding.key(crate::bindings::Action::StandOrLay, true);
    }
    if let Some(slot) = &jig_slot {
        return guide_to_slot(view, slot, name == "jigback");
    }
    hold(view, target, settle)
}

/// Carries what the hands hold to `slot` as a player would: looking at the slot, turning
/// the part to it until the staked outline's jig engages, then held seated in it. The
/// camera returned looks at the slot (from the eyes, or from behind for `jigback`).
fn guide_to_slot(
    view: &mut PlanetView,
    slot: &creeer_building::draft::WorldSlot,
    behind: bool,
) -> Result<Camera, String> {
    let step = Duration::from_millis(10);
    let deadline = Instant::now() + Duration::from_secs(25);
    let mut seated_since: Option<Instant> = None;
    loop {
        let avatar = view.session.connection.avatar().ok_or("no avatar")?;
        let up = avatar.position.normalize();
        let camera = looking_at(view, slot.centre).ok_or("no avatar")?;
        if view.draft.engaged.is_none()
            && let Some(load) = view.session.connection.own_load()
            && let Some(pose) = view.session.connection.poses().get(&load).copied()
        {
            let axis_now = pose.orientation * DVec3::X;
            let dir = if axis_now.dot(slot.axis()) < 0.0 {
                -slot.axis()
            } else {
                slot.axis()
            };
            view.holding.queue_yaw(creeer_math::det::atan2(
                axis_now.cross(dir).dot(up),
                axis_now.dot(dir),
            ));
        }
        view.holding.update_with_draft(
            &camera,
            &mut view.session.connection,
            Some(&mut view.draft),
        );
        view.session
            .update(step.as_secs_f64(), (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(step);
        let seated = view.session.connection.own_load().is_some_and(|load| {
            view.session.connection.poses().get(&load).is_some_and(|p| {
                (p.position - slot.centre).length() < 0.04
                    && (p.orientation * DVec3::X).dot(slot.axis()).abs() > 0.98
            })
        });
        seated_since = if seated {
            Some(seated_since.unwrap_or_else(Instant::now))
        } else {
            None
        };
        if seated_since.is_some_and(|t| t.elapsed() >= Duration::from_millis(500)) {
            break;
        }
        if Instant::now() >= deadline {
            return Err("the part was never guided into its slot".into());
        }
    }
    let avatar = view.session.connection.avatar().ok_or("no avatar")?;
    let up = avatar.position.normalize();
    let eye = creeer_sim::reach::eye(avatar.position, up);
    if behind {
        let dir = (slot.centre - eye).normalize();
        Ok(crate::planet_view::place(eye - dir * 2.4 + up * 1.15, dir))
    } else {
        looking_at(view, slot.centre).ok_or_else(|| "no avatar".to_string())
    }
}

/// The player's own person in view `name`, if it is seen in first person (a build view, a
/// things view or the HUD's): drawn from within as the game draws it (`People::first_person`;
/// G2.11 Q: these frames had left the body out, a held part floating with no arms).
pub(crate) fn first_person(view: &PlanetView, name: &str) -> Option<u32> {
    let own = (view.session.connection.welcome.as_ref()).map(|w| w.avatar.0);
    // `jigback` is the same scene from behind: not first person.
    let first = ["post", "rail", "reach", "carry", "jig"].contains(&name)
        || crate::planet_shot_things::VIEWS.contains(&name)
        || crate::hud_shot::VIEWS.contains(&name);
    own.filter(|_| first)
}
/// Runs the game for `seconds` of real time (the hosted server steps on its own; the client
/// takes in what it is told), first until the client has joined.
pub(crate) fn play(view: &mut PlanetView, seconds: f64) -> Result<(), String> {
    let start = Instant::now();
    let step = Duration::from_millis(10);
    while view.session.connection.status() != &creeer_server::client::Status::Joined {
        if start.elapsed() > Duration::from_secs(10) {
            return Err("the hosted server did not welcome the client".into());
        }
        view.session
            .update(step.as_secs_f64(), (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(step);
    }
    let start = Instant::now();
    while start.elapsed().as_secs_f64() < seconds {
        view.session
            .update(step.as_secs_f64(), (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(step);
    }
    Ok(())
}
