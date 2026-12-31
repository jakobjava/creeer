//! From the drawing pad to the wood, through the whole client and server, at the bench of
//! `--drawing`: with a player's own doings only.

use crate::planet_view::PlanetView;
use creeer_building::radial_pattern::RadialPattern;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::Command;
use creeer_render::Camera;
use creeer_server::play::cog::CogSite;
use creeer_sim::reach;
use creeer_sim::solid::{MARK_COAL, MARK_SMUDGE, SolidBody};
use std::time::{Duration, Instant};

/// The blank's middle.
const BLANK: [f64; 3] = [0.28, 0.93, -0.08];

struct Player {
    view: PlanetView,
    site: CogSite,
}

impl Player {
    fn camera(&self) -> Camera {
        let me = (self.view.session.connection.avatar()).map_or(self.site.ground, |a| a.position);
        let eye = reach::eye(me, me.normalize());
        let at = self.site.at(BLANK[0], BLANK[1], BLANK[2]);
        crate::planet_view::place(eye, (at - eye).normalize())
    }

    /// Looks at the blank as the game's frames go until `done`, or for so many seconds.
    fn goes_on(&mut self, secs: f64, done: impl Fn(&PlanetView) -> bool) -> bool {
        let (began, mut was) = (Instant::now(), Instant::now());
        while began.elapsed().as_secs_f64() < secs {
            if done(&self.view) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
            let now = Instant::now();
            let dt = (now - std::mem::replace(&mut was, now)).as_secs_f64();
            let camera = self.camera();
            (self.view.holding).update(&camera, &mut self.view.session.connection);
            let steps = self.view.holding.steps_up(DVec3::ZERO);
            let walk = self.view.work.walk().unwrap_or(steps);
            (self.view.session).update(dt, (walk, false, DVec3::ZERO));
            self.view.work_frame(dt, &camera);
        }
        false
    }

    fn solid(&self, sheet: bool) -> Option<(EntityId, &SolidBody)> {
        let solids = &self.view.session.connection.solids;
        let is = |s: &SolidBody| s.is_sheet() == sheet;
        solids.iter().find(|(_, s)| is(s)).map(|(id, s)| (*id, s))
    }

    /// How long the lines of `style` are on the sheet, or on the blank (m).
    fn drawn(&self, sheet: bool, style: u8) -> f64 {
        let marks = self.solid(sheet).map_or(&[][..], |(_, s)| &s.marks);
        (marks.iter().filter(|m| m.style == style))
            .map(|m| (m.b - m.a).length())
            .sum()
    }
}

/// Taken off the pad the drawing is in the hands; laid on the blank and rubbed, its lines are on
/// the wood where the hand went, and it is smudged there.
#[test]
fn a_drawing_goes_from_the_pad_onto_the_wood() {
    let (mut view, site, _) =
        crate::board_site::view(crate::board_site::Lies::Blank).expect("the bench");
    view.walking = true;
    let mut p = Player { view, site };
    let joined = |v: &PlanetView| v.session.connection.avatar().is_some();
    assert!(p.goes_on(15.0, joined), "never joined");
    p.goes_on(0.8, |_| false);
    p.view.draft.pad.request_print = Some(RadialPattern::gear_guide(12));
    let feet = p.view.session.connection.avatar().expect("me").position;
    let print = p.view.draft.pad.print_at(Some(feet)).expect("a drawing");
    p.view.send(Command::PrintPattern(print));
    let holds = |v: &PlanetView| v.session.connection.own_load().is_some();
    assert!(p.goes_on(5.0, holds), "it is not in the hands");
    p.goes_on(1.0, |_| false);
    p.view.grab_or_drop(&p.camera());
    p.view.holding.release_placing();
    assert!(p.goes_on(6.0, |v| !holds(v)), "it was not laid down");
    p.goes_on(1.0, |_| false);
    let camera = p.camera();
    let aimed = p.view.aimed_now(&camera).expect("something");
    let (sheet, _) = p.solid(true).expect("the sheet");
    assert_eq!(aimed.aimed.body, Some(sheet), "it lies elsewhere");
    assert!(p.view.may_rub(&aimed));
    assert!(p.view.begin_work(&camera));
    assert!(p.view.work.rubs());
    p.goes_on(1.5, |_| false);
    assert!(
        p.drawn(false, MARK_COAL) <= 0.0,
        "drawn before it is rubbed"
    );
    p.view.work.press(true, &p.view.session.connection);
    for x in [-400.0, 400.0, 400.0] {
        p.view.work.mouse((x, 0.0), &p.view.session.connection);
        p.goes_on(0.6, |_| false);
    }
    p.view.work.press(false, &p.view.session.connection);
    p.goes_on(0.5, |_| false);
    let (on, smudged) = (p.drawn(false, MARK_COAL), p.drawn(true, MARK_SMUDGE));
    let all = p.drawn(true, MARK_COAL);
    println!("{on:.3} m of {all:.3} m on the wood, {smudged:.3} m smudged");
    assert!(on > 0.2 && on < 0.8 * all, "{on} m of {all} m");
    assert!((on / smudged - 1.0).abs() < 0.03);
}
