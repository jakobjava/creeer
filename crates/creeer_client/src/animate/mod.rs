//! Procedural animation on the client (G1.3g, ADR-0026 decision 9; G1.4a, ADR-0027): each
//! character's bones from its simulated body, its motion and the ground. The trunk is the
//! simulated body (its up, where it is), turned to the way it moves (the body itself, a box,
//! never turns) and leaning into its speed and acceleration; the legs walk or run at the
//! cadence measured people use at its speed (`gait.rs`), their feet planted where they land and
//! placed by inverse kinematics on the ground found under them, the hips lowered where a foot
//! cannot reach (Johansen 2009); the arms swing against the legs as measured (`upper.rs`). A
//! change between standing, stepping, the air and the water is smoothed by inertialization
//! (`pose.rs`). Fallen, the bones are the ragdoll's segments exactly; standing up blends from
//! there. Nothing is sent: it is drawn from what the client already has.

mod aloft;
#[cfg(test)]
mod anatomy;
mod arms;
mod facing;
pub mod feet;
pub mod gait;
pub mod grasp;
pub mod hands;
mod hips;
mod holding;
mod inertial;
mod laying;
mod leap;
mod pose;
mod recorded;
mod regrip;
mod resting;
pub mod skeleton;
mod stand;
mod steady;
mod stop;
mod trunk;
mod upper;
mod wield;
mod winding;
mod working;
mod wrist;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use feet::{Foot, Ground};
pub use hands::Hold;
use hands::{HandShape, Hands};
pub use laying::Lain;
use pose::{Mode, Smoother};
use std::collections::HashMap;
use std::rc::Rc;
pub use winding::Upper;
pub use working::Work;

/// Standing up from the ragdoll takes this long (s).
const RISE: f64 = 0.8;

/// A character to animate: where its body is and whether it has fallen.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// Its body's centre and orientation.
    Standing(DVec3, DQuat),
    /// Its ragdoll's bones.
    Fallen(Vec<Frame64>),
}

#[derive(Clone, Debug)]
struct State {
    centre: DVec3,
    /// Its body's up, as last seen standing.
    upright: Option<DVec3>,
    velocity: DVec3,
    /// How fast it rises (m/s, as last seen) and how fast it gathers speed downward (m/s²,
    /// followed): in the air, as fast as it falls.
    climb: f64,
    sinking: f64,
    /// The time since the body was last seen to move (s), and whether it jumped then.
    unseen: f64,
    leapt: bool,
    leap: leap::Leap,
    heading: DVec3,
    /// The pelvis's yaw rate about the body's up (rad/s, signed), and the trunk's and head's
    /// twists from square (rad, each with its rate): how facing turns (`facing.rs`).
    pelvis_rate: f64,
    /// The pelvis is coming round to the way looked (`facing.rs`).
    squaring: bool,
    /// How far the pelvis has yet to turn (rad, signed).
    turning_to: f64,
    twist: [f64; 4],
    /// How much faster than its gait in-place steps hurry (1 to 2, smoothed): turning round
    /// steps small and quick, as people pivot, without the stride's rate jumping (`stand.rs`).
    haste: f64,
    /// Its acceleration along the way it faces (m/s²), as the trunk leans into it.
    ahead: f64,
    /// Its velocity and how fast it gathers it along itself, followed closely (`stop::Slowing`).
    slowing: stop::Slowing,
    /// Through the stride: 0 the right foot lands, 0.5 the left.
    phase: f64,
    feet: Option<[Foot; 2]>,
    time: f64,
    /// The last bones drawn, and standing up: the ragdoll's bones it rises from, and how long.
    last: Vec<Frame64>,
    rising: Option<(Vec<Frame64>, f64)>,
    fallen: bool,
    /// Stepping (not standing still), and stopping (the last step on, at `pace`, m/s).
    stepping: bool,
    stopping: bool,
    /// Stopping: each foot has been in the air since the stop began (one landing ends it).
    stop_up: [bool; 2],
    /// Coming to rest over its feet where they stand (`stop::halted`).
    halted: bool,
    pace: f64,
    /// How the arms carry themselves: 0 walking, 1 running.
    carriage: f64,
    /// How far the hips were lowered last (m), and how fast they are going down (m/s).
    drop: f64,
    lowering: f64,
    /// A tool's swing, through it (`Animator::swing`), and its aim's pitch above level (rad).
    swing: Option<f64>,
    swing_pitch: f64,
    /// The ground's normal under each foot.
    soles: [DVec3; 2],
    /// What it strikes with, swung in its hand (`wield.rs`).
    wield: wield::Wield,
    working: working::Working,
    /// What the hands hold (G2.10, `holding.rs`), and whether they still do (let go, the arms
    /// come back from it); how far the arms reach for it (0 to 1); each hand's hold on it, in
    /// its frame; the fingers' holds drawn (right, left); the stoop's lean (rad) and the hips'
    /// drop and way back (m), each with its rate; the hands' shapes at rest.
    held: Option<grasp::Load>,
    holding: bool,
    /// Where its eyes look, seen through them (`Animator::looking`).
    looking: Option<DVec3>,
    reaching: f64,
    grasps: [Option<grasp::Reach>; 2],
    holds: [Hold; 2],
    /// The holds chosen (`grasp_choose.rs`), which the hands slide to; the elbows' places; how
    /// long it has been held and the arms have been uneasy holding it so (s); on the ground.
    chosen: [Option<grasp::Reach>; 2],
    swivels: [Option<arms::Bent>; 2],
    held_for: f64,
    /// How the load was turned before the trunk when its holds were chosen, and last frame.
    turned_so: [DQuat; 2],
    uneasy: f64,
    grounded: bool,
    stoop: [f64; 8],
    /// What its free hand holds down while the other strikes it (`steady.rs`).
    steady: steady::Steady,
    hands: [HandShape; 2],
    fingers: Option<Rc<Hands>>,
    /// What it did last frame, and its poses smoothed across changes.
    mode: Mode,
    smoother: Smoother,
}

/// Every character's animation, by a key of the caller's (an entity).
#[derive(Debug, Default)]
pub struct Animator {
    states: HashMap<u32, State>,
    /// The hands' shapes at rest, the model's (`Hands::shapes`); none: the ragdoll's.
    hands: Option<Rc<Hands>>,
}

impl Animator {
    /// The model's hands from now on (their arms are placed by where they touch what they hold).
    pub fn set_hands(&mut self, hands: Hands) {
        self.hands = Some(Rc::new(hands));
    }

    /// Character `key`'s bones this frame, `dt` seconds after the last, its `body` as given.
    pub fn bones(&mut self, key: u32, body: &Body, dt: f64, ground: &dyn Ground) -> Vec<Frame64> {
        let state = self.states.entry(key).or_insert_with(|| State::new(body));
        if state.fingers.is_none()
            && let Some(hands) = &self.hands
        {
            (state.hands, state.fingers) = (hands.shapes(), Some(Rc::clone(hands)));
        }
        state.time += dt;
        let bones = match body {
            Body::Fallen(bones) => {
                state.fallen = true;
                state.feet = None;
                bones.clone()
            }
            Body::Standing(centre, orientation) => {
                if state.fallen {
                    state.fallen = false;
                    state.rising = Some((state.last.clone(), 0.0));
                    state.centre = *centre;
                    state.velocity = DVec3::ZERO;
                }
                let standing = state.stand(*centre, *orientation, dt, ground);
                match &mut state.rising {
                    Some((from, t)) => {
                        *t += dt;
                        let x = (*t / RISE).min(1.0);
                        let blended = blend(from, &standing, x * x * (3.0 - 2.0 * x));
                        if x >= 1.0 {
                            state.rising = None;
                        }
                        blended
                    }
                    None => standing,
                }
            }
        };
        state.last.clone_from(&bones);
        bones
    }

    /// Character `key`'s tool swing, `progress` through it (−1 its pose, 0 raised, 1 struck, 2
    /// its pose again; none: no swing; `upper::swing`), timed to the server's strikes (G1.4e)
    /// and aimed `pitch` rad above level at its locked target. The right arm follows it.
    pub fn swing(&mut self, key: u32, progress: Option<f64>, pitch: f64) {
        if let Some(state) = self.states.get_mut(&key) {
            state.swing = progress;
            state.swing_pitch = pitch;
        }
    }

    /// Where character `key`'s swing strikes (the world), if that is known.
    pub fn aims(&mut self, key: u32, at: Option<DVec3>) {
        if let Some(state) = self.states.get_mut(&key) {
            state.wield.aim = at;
        }
    }

    /// What character `key` strikes with and where it is drawn, swung in its hand, if it is.
    pub fn wielded(&self, key: u32) -> Option<(u32, Frame64)> {
        self.states.get(&key)?.wield.drawn
    }

    /// What character `key`'s hands hold this frame (G2.10), if anything: its arms reach where
    /// they hold it, and it stoops to it held low. A load not the one held before is taken anew
    /// (the hands placed on it at once, the arms reaching out to it). Taken by reference and
    /// cloned only when it changes: the snapshot builds a load every frame, and copying it
    /// (its hull points) every frame allocated in the frame path (review minor 8).
    pub fn holding(&mut self, key: u32, load: Option<&grasp::Load>) {
        if let Some(state) = self.states.get_mut(&key) {
            state.holding = load.is_some();
            if let Some(load) = load {
                let unchanged = state.held.as_ref().is_some_and(|h| {
                    h.id == load.id
                        && h.frame == load.frame
                        && h.grip == load.grip
                        && h.one_hand == load.one_hand
                        && h.centre == load.centre
                        && h.half == load.half
                        && h.ball == load.ball
                        // A reshaped hull (a new cut) with the same box: its surface
                        // points are new corners (a new shared Arc), so the grasp
                        // targets must refresh too (review minor 4).
                        && std::sync::Arc::ptr_eq(&h.points, &load.points)
                });
                if !unchanged {
                    // Another thing, or another shape of it, is taken anew.
                    if (state.held.as_ref()).is_some_and(|h| {
                        h.id != load.id
                            || h.half != load.half
                            || h.one_hand != load.one_hand
                            || !std::sync::Arc::ptr_eq(&h.points, &load.points)
                    }) {
                        state.take_anew();
                    }
                    state.held = Some(load.clone());
                }
            }
        }
    }

    /// Where character `key` looks this frame, if the player sees through its eyes (first
    /// person, G2.11): standing, its body turns to face that way as it does to what it holds.
    /// (Facing the way it last walked, looking aside and down the eyes saw its own shoulder and
    /// collar.)
    pub fn looking(&mut self, key: u32, way: Option<DVec3>) {
        if let Some(state) = self.states.get_mut(&key) {
            state.looking = way;
        }
    }

    /// The way character `key`'s trunk faces, level: what they carry goes with it (ADR-0128).
    pub fn trunk(&self, key: u32) -> Option<DVec3> {
        let s = self.states.get(&key).filter(|s| !s.fallen)?;
        let up = s.upright?;
        Some(DQuat::from_axis_angle(up, s.twist[0]) * s.heading)
    }

    /// How character `key`'s fingers hold this frame (right, left).
    pub fn holds(&self, key: u32) -> [Hold; 2] {
        self.states
            .get(&key)
            .map_or([Hold::Relaxed; 2], |s| s.holds)
    }

    /// Character `key`'s feet as last drawn: where each stands and whether it is on the ground
    /// (for its footsteps' sound, ADR-0037), if it walks.
    pub fn feet(&self, key: u32) -> Option<[(DVec3, bool); 2]> {
        let feet = self.states.get(&key)?.feet.as_ref()?;
        Some(feet.map(|f| (f.plant, f.down)))
    }

    /// Forgets the characters not in `keep`.
    pub fn retain(&mut self, keep: &[u32]) {
        self.states.retain(|k, _| keep.contains(k));
    }
}

/// Each bone from `a` towards `b` by `x`.
fn blend(a: &[Frame64], b: &[Frame64], x: f64) -> Vec<Frame64> {
    a.iter()
        .zip(b)
        .map(|(a, b)| {
            Frame64::new(
                a.position.lerp(b.position, x),
                a.rotation.slerp(b.rotation, x),
            )
        })
        .collect()
}

impl State {
    fn new(body: &Body) -> Self {
        let (centre, orientation) = match body {
            Body::Standing(c, q) => (*c, *q),
            Body::Fallen(b) => (b[0].position, b[0].rotation),
        };
        Self {
            centre,
            upright: None,
            velocity: DVec3::ZERO,
            climb: 0.0,
            sinking: 0.0,
            unseen: 0.0,
            leapt: false,
            leap: leap::Leap::default(),
            heading: orientation * DVec3::Z,
            pelvis_rate: 0.0,
            squaring: false,
            turning_to: 0.0,
            twist: [0.0; 4],
            haste: 1.0,
            ahead: 0.0,
            slowing: stop::Slowing::default(),
            phase: 0.0,
            feet: None,
            time: 0.0,
            last: Vec::new(),
            rising: None,
            fallen: matches!(body, Body::Fallen(_)),
            stepping: false,
            stopping: false,
            halted: false,
            pace: 0.0,
            carriage: 0.0,
            drop: 0.0,
            lowering: 0.0,
            swing: None,
            swing_pitch: 0.0,
            soles: [DVec3::Y; 2],
            wield: wield::Wield::default(),
            working: working::Working::default(),
            held: None,
            holding: false,
            looking: None,
            reaching: 0.0,
            grasps: [None; 2],
            chosen: [None; 2],
            swivels: [None; 2],
            held_for: 0.0,
            turned_so: [DQuat::IDENTITY; 2],
            uneasy: 0.0,
            grounded: false,
            holds: [Hold::Relaxed; 2],
            stoop: [0.0; 8],
            steady: steady::Steady::default(),
            hands: [0, 1].map(HandShape::approximate),
            fingers: None,
            stop_up: [false; 2],
            mode: Mode::Standing,
            smoother: Smoother::default(),
        }
    }
}

#[cfg(test)]
#[path = "animate_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "probe_tests.rs"]
mod probe_tests;

#[cfg(test)]
#[path = "turning_tests.rs"]
mod turning_tests;

#[cfg(test)]
#[path = "anatomy_tests.rs"]
mod anatomy_tests;

#[cfg(test)]
#[path = "working_tests.rs"]
mod working_tests;
