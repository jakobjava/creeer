//! Tests of what is heard of a blade at work (ADR-0037), with a player's own commands: it sounds as
//! long as it goes through the wood, and at no other time.

use super::hand_tests::{FRAME, KNIFE, clamped};
use super::*;
use crate::sounds::{Heard, Sounds};
use crate::work_view::Working;

/// What was heard, frame by frame, and by whom.
struct Ears {
    sounds: Sounds,
    heard: Vec<Option<Working>>,
}

impl Ears {
    fn new() -> Self {
        Self {
            sounds: Sounds::recording(),
            heard: Vec::new(),
        }
    }

    /// Looks at `at` for `secs`, the mouse going so far a frame.
    fn listen(
        &mut self,
        p: &mut Player,
        at: [f64; 3],
        secs: f64,
        mouse: impl Fn(f64) -> (f64, f64),
    ) {
        let began = Instant::now();
        while began.elapsed().as_secs_f64() < secs {
            let by = mouse(began.elapsed().as_secs_f64());
            p.view.work.mouse(by, &p.view.session.connection);
            p.looks(at, FRAME);
            let c = &p.view.session.connection;
            let camera = p.camera(at);
            let working = p.view.work.working(c.drawn_at());
            let heard = Heard {
                connection: c,
                terrain: &p.view.terrain,
                ears: (camera.position, camera.right()),
                feet: &|_| None,
                aimed: &|| None,
                member: &|_| None,
                fastener: None,
                working,
            };
            self.sounds.gather(&heard, FRAME);
            self.heard.push(working);
        }
    }

    /// The share of the frames since last asked in which the blade was heard, its mean speed then
    /// (m/s), and the sounds asked for.
    fn since(&mut self) -> (f64, f64, u64) {
        let heard = std::mem::take(&mut self.heard);
        let speeds: Vec<f64> = heard.iter().flatten().map(|w| w.speed).collect();
        #[allow(clippy::cast_precision_loss)] // frames
        let (n, all) = (speeds.len() as f64, heard.len() as f64);
        let asked = std::mem::take(&mut self.sounds.cost.kinds[6]);
        (n / all, speeds.iter().sum::<f64>() / n.max(1.0), asked)
    }
}

/// The hand to and fro, 0.9 times a second.
fn to_and_fro(far: f64) -> impl Fn(f64) -> f64 {
    move |t| far * det::sin_cos(t * 5.6).1
}

#[test]
fn a_saw_is_heard_as_long_as_it_saws() {
    let (mut p, blank) = clamped(SAW, [-0.6, 0.0, -0.62]);
    let mut ears = Ears::new();
    assert!(p.view.begin_work(&p.camera(FACE)));
    ears.listen(&mut p, FACE, 2.0, |_| (0.0, 0.0));
    assert_eq!(ears.since(), (0.0, 0.0, 0), "it only lies there");
    p.view.work.press(true, &p.view.session.connection);
    let draws = to_and_fro(45.0);
    ears.listen(&mut p, FACE, 3.0, |t| (0.0, draws(t)));
    let w = ears.heard.iter().flatten().last().copied().expect("heard");
    let (share, speed, asked) = ears.since();
    println!("saw: {share:.2} of the time, {speed:.2} m/s, {asked} asked, {w:?}");
    assert!(
        share > 0.8 && (0.2..1.7).contains(&speed),
        "{share} {speed}"
    );
    assert!(asked > 10 && w.body == blank && w.pitch > 0.0 && w.width > 0.0);
    p.view.work.press(false, &p.view.session.connection);
    ears.listen(&mut p, FACE, 0.3, |_| (0.0, 0.0));
    ears.since();
    ears.listen(&mut p, FACE, 0.5, |_| (0.0, 0.0));
    assert_eq!(ears.since(), (0.0, 0.0, 0), "let go of, it is still");
}

#[test]
fn a_knife_is_heard_while_it_shaves() {
    let (mut p, blank) = clamped(KNIFE, [-0.05, 0.0, -0.85]);
    let mut ears = Ears::new();
    assert!(p.view.begin_work(&p.camera(FACE)));
    let goes = to_and_fro(12.0);
    ears.listen(&mut p, FACE, 2.0, |t| (goes(t), 0.0));
    assert_eq!(ears.since().0, 0.0, "it goes over it without cutting");
    p.view.work.press(true, &p.view.session.connection);
    ears.listen(&mut p, FACE, 4.0, |t| (goes(t), goes(t)));
    let w = ears.heard.iter().flatten().last().copied().expect("heard");
    let (share, speed, asked) = ears.since();
    println!("knife: {share:.2} of the time, {speed:.2} m/s, {asked} asked, {w:?}");
    assert!(
        (0.05..1.0).contains(&share) && (0.02..1.5).contains(&speed),
        "{share} {speed}"
    );
    assert!(asked > 2 && w.body == blank && w.pitch == 0.0 && w.width > 0.0);
}
