//! The players' characters as the client draws them (G1.3e, ADR-0026 decisions 6–8): the
//! engineer skinned on his ragdoll's fifteen bones and his fingers' thirty (G1.4b), in his look's
//! outfit and colours. Standing,
//! every bone is the body's frame (G1.3g animates the limbs); fallen, each bone is its segment.

use crate::animate::feet::Ground;
use crate::animate::hands::{Hands, Hold};
use crate::animate::{Animator, Body, Work};
use crate::people_held::{carried, in_hand};
use creeer_art::Palette;
use creeer_art::model::{Entry, Model};
use creeer_art::wearable::{Wearable, visible};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::Look;
use creeer_render::skin::{OutfitId, SkinnedId, SkinnedMeshData};
use creeer_render::{Character, Material, Renderer, Scene};
use creeer_sim::character::bones::{SEGMENT_NAMES, STARTING_OUTFIT, finger_bones};
use std::collections::HashMap;

/// The head's segment (the ragdoll's order), and the eyes' place in it: ahead of the head's
/// centre when level, shifting forward/down as the view pitches down (a head tilting about the neck).
const HEAD: usize = 2;
const EYE_AHEAD: f64 = 0.11;
const LOOK_DOWN_AHEAD: f64 = 0.16;
const LOOK_DOWN_LIFT: f64 = 0.04;

/// Parts kept on the player's own first-person body (head/face/hair/neck/headgear omitted).
fn shown_first_person(part: &creeer_art::model_skin::Part) -> bool {
    !matches!(part.region.as_str(), "head" | "face" | "hair" | "neck")
}

/// And with the eyes down at the hands' work: the arms alone, or the chest hides it.
fn shown_at_work(part: &creeer_art::model_skin::Part) -> bool {
    ["hand.", "forearm.", "upper_arm."]
        .iter()
        .any(|r| part.region.starts_with(r))
}

/// The grey the player's colour is laid on at half strength (`art-style.md` §3.3, FFF-218;
/// `art/engineer/outfit.py`).
const JACKET_BASE: [u8; 3] = [0x5c, 0x5a, 0x57];
const JACKET_STRENGTH: f64 = 0.5;

/// A person to draw: who (a key the animation knows them by), how they look, and their body.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnPerson {
    pub key: u32,
    pub look: Look,
    pub body: Body,
    /// How long ago it began the swing it is in (G1.4e; s), if any.
    pub swing: Option<f64>,
    /// Its swing as captured when it began (a made tool's own, timed as the server's).
    pub captured: Option<creeer_server::client::CapturedSwing>,
    /// Its swing's aim above level (rad), if known (the player's own locked aim).
    pub swing_pitch: Option<f64>,
    /// Where its swing strikes (the world), if known.
    pub swing_aim: Option<DVec3>,
    /// What is in its one hand, as drawn where it is carried (`people_held.rs`).
    pub in_hand: Vec<crate::part_view::Thing>,
    /// What its hands hold (G1.4f) but a made tool (`made`), and what its free hand steadies.
    pub holding: Option<crate::animate::grasp::Load>,
    pub steadying: Option<crate::animate::grasp::Load>,
    /// A made tool in its right hand (G1.10): its pieces about its centre, and the grip there.
    pub made: Option<(Vec<creeer_net::message::Part>, DVec3)>,
}

/// Where a bone of the model is drawn from: a segment of the ragdoll, or a finger bone
/// (`bones::finger_bones`' order), or a shoulder (`people_skin.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Segment(usize),
    Finger(usize),
    Shoulder(usize),
}

/// The engineer, registered with a renderer, and his outfits.
pub struct People {
    palette: Palette,
    model: Model,
    wearables: Vec<Wearable>,
    id: SkinnedId,
    /// For each of the model's bones, the ragdoll segment it is or the finger bone (G1.4b).
    bone_of: Vec<Source>,
    /// The fingers at rest, if the model has them.
    hands: Option<Hands>,
    /// Each outfit's meshes: whole, headless (first person), and the arms alone.
    outfits: HashMap<Vec<String>, [OutfitId; 3]>,
    /// Their animation (G1.3g).
    pub(crate) animator: Animator,
    /// The local player's own avatar key (faces `looking` while holding/wielding in third person).
    pub own: Option<u32>,
    /// The person seen from within (first person, G2.11): drawn without head, neck or headgear,
    /// so the eyes see their own arms, hands and what they hold cleanly.
    pub first_person: Option<u32>,
    /// What their own hands work at (`work_view.rs`).
    pub working: Option<Work>,
    /// Where that person's eyes look (the view's way): standing, the body faces it.
    pub looking: Option<DVec3>,
    /// That person's eyes as last drawn (the camera follows there, G2.11: `planet_camera::Eyes`).
    eye: Option<DVec3>,
    /// The own body's bones and how its hands hold, as last drawn (`people_measure.rs`).
    own_drawn: Option<(Vec<Frame64>, [Hold; 2])>,
}

#[path = "people_skin.rs"]
mod skin;

#[path = "people_measure.rs"]
pub(crate) mod measure;

impl std::fmt::Debug for People {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("People")
            .field("outfits", &self.outfits.len())
            .finish_non_exhaustive()
    }
}

impl People {
    /// Loads the engineer from the packs into `renderer`, with the outfits worn so far: the
    /// starting outfit and the base layer alone ("naked").
    ///
    /// # Errors
    /// If the packs have no engineer, or his bones are not the ragdoll's segments.
    pub fn register(renderer: &mut Renderer) -> Result<Self, String> {
        let data = crate::content::data();
        let palette = Palette::from_data(&data)?;
        let entry = (Entry::all(&data)?.into_iter())
            .find(|e| e.name == "engineer")
            .ok_or("the packs have no engineer")?;
        let bytes = data.binary(&entry.file).map_err(|e| e.to_string())?;
        let mut model = Model::read(bytes, &palette)?;
        let fingers = finger_bones();
        let mut bone_of = (model.bones.iter())
            .map(|b| {
                (SEGMENT_NAMES
                    .iter()
                    .position(|s| *s == b.name)
                    .map(Source::Segment))
                .or_else(|| {
                    fingers
                        .iter()
                        .position(|f| *f == b.name)
                        .map(Source::Finger)
                })
            })
            .collect::<Option<Vec<Source>>>()
            .filter(|v| v.iter().filter(|s| matches!(s, Source::Segment(_))).count() == 15)
            .ok_or("the engineer's bones are not the ragdoll's segments and the fingers")?;
        let hands = Hands::new(&model.bones);
        skin::wind_along_the_arms(&mut model)?;
        bone_of.extend([Source::Shoulder(0), Source::Shoulder(1)]);
        let mut animator = Animator::default();
        if let Some(h) = &hands {
            animator.set_hands(h.clone());
        }
        let levels = entry.levels.ok_or("the engineer's levels have no errors")?;
        let id = renderer.add_skinned(&SkinnedMeshData::new(&model, levels));
        let mut people = Self {
            palette,
            wearables: Wearable::all(&data)?,
            model,
            id,
            bone_of,
            hands,
            outfits: HashMap::new(),
            animator,
            own: None,
            first_person: None,
            looking: None,
            working: None,
            eye: None,
            own_drawn: None,
        };
        for worn in [&STARTING_OUTFIT[..], &["base_layer"]] {
            people.add_outfit(renderer, worn);
        }
        Ok(people)
    }

    /// Makes the outfit `worn` (wearables by name) drawable: its visible parts merged into one
    /// index list a level (`wearable::visible`), plus a headless variant for first person.
    pub fn add_outfit(&mut self, renderer: &mut Renderer, worn: &[&str]) {
        let names: Vec<String> = worn.iter().map(|&w| w.to_owned()).collect();
        if !self.outfits.contains_key(&names) {
            let parts = visible(&self.model, &self.wearables, worn);
            let full = renderer.add_outfit(self.id, &parts);
            let [headless, hands] = [shown_first_person, shown_at_work].map(|shown| {
                let kept: Vec<_> = parts.iter().copied().filter(|p| shown(p)).collect();
                renderer.add_outfit(self.id, &kept)
            });
            self.outfits.insert(names, [full, headless, hands]);
        }
    }

    /// The eyes of the person seen from within ([`Self::first_person`]) as last drawn, standing.
    pub fn eye(&self) -> Option<DVec3> {
        self.eye
    }

    /// Person `key`'s feet as last drawn (their footsteps' sound: `sounds.rs`).
    pub fn feet(&self, key: u32) -> Option<[(DVec3, bool); 2]> {
        self.animator.feet(key)
    }

    /// The people into `scene` as drawn this frame, `dt` after the last, on `ground`, with
    /// their tools. Returns made tools' pieces in their hands as boxes for the caller.
    pub fn draw(
        &mut self,
        people: &[DrawnPerson],
        dt: f64,
        ground: &dyn Ground,
        scene: &mut Scene,
    ) -> Vec<(DVec3, DQuat, DVec3, [u8; 3])> {
        let mut in_hands = Vec::new();
        self.eye = None;
        let keys: Vec<u32> = people.iter().map(|p| p.key).collect();
        self.animator.retain(&keys);
        for p in people {
            // Timed by its captured swing (captured when it began, as the server's); a swing
            // nothing captured draws no swing pose.
            let swing = match (p.captured, p.swing) {
                (Some(cap), Some(s)) => cap.swing.progress(s),
                _ => None,
            };
            self.animator
                .swing(p.key, swing, p.swing_pitch.unwrap_or(0.0));
            self.animator.aims(p.key, p.swing_aim);
            self.animator.holding(p.key, p.holding.as_ref());
            self.animator.steadying(p.key, p.steadying.as_ref());
            let seen_from = self.first_person == Some(p.key);
            // One's own body faces where the eyes look (head/trunk lead, pelvis follows).
            let face_aim = seen_from || self.own == Some(p.key);
            (self.animator).looking(p.key, self.looking.filter(|_| face_aim));
            // (Seen from outside, the body stands as it does: only the eyes lean in.)
            let mut work = self.working.filter(|_| face_aim);
            work.iter_mut()
                .filter(|_| !seen_from)
                .for_each(|w| w.leans = None);
            self.animator.works(p.key, work);
            let bones = self.animator.bones(p.key, &p.body, dt, ground);
            // Seen from within: omit head/neck/headgear, shift eyes forward looking down.
            let headless = seen_from && matches!(p.body, Body::Standing(..));
            if headless
                && let Body::Standing(_, body_rot) = p.body
                && let Some(&head) = bones.get(HEAD)
            {
                let up = body_rot * DVec3::Y;
                let down = self.looking.map_or(0.0, |w| (-w.dot(up)).clamp(0.0, 1.0));
                let head_centre =
                    head.transform_point(creeer_sim::character::bones::centres()[HEAD]);
                let fwd = (head.rotation * DVec3::Z)
                    .reject_from(up)
                    .try_normalize()
                    .unwrap_or_else(|| head.rotation * DVec3::Z);
                self.eye = Some(
                    head_centre
                        + fwd * (EYE_AHEAD + LOOK_DOWN_AHEAD * down)
                        + up * (LOOK_DOWN_LIFT * down),
                );
            }
            let made = p
                .made
                .as_ref()
                .map(|(parts, grip)| (parts, *grip, carried(parts, *grip)));
            // The fingers closed on a tool's handle, else as the arms reach what they hold.
            let [held, left] = self.animator.holds(p.key);
            let right = match &made {
                Some((.., hold)) => self.animator.grips(p.key, *hold),
                _ => held,
            };
            if let (Some((parts, grip, hold)), Some(hands)) = (made, &self.hands) {
                let mut frame = bones[5] * hands.shapes()[0].rest(hold);
                // (At work the blade is where it is: the hand is on it.)
                if let Some(work) = work {
                    let s = self.animator.at_work(p.key);
                    frame = Frame64::new(
                        frame.position.lerp(work.grip.position, s),
                        frame.rotation.slerp(self.animator.turned(p.key, &work), s),
                    );
                }
                in_hands.extend(in_hand(parts, grip, frame));
            }
            if face_aim {
                self.own_drawn = Some((bones.clone(), [right, left]));
            }
            let seen = match work.filter(Work::close) {
                Some(_) if headless => 2,
                _ => usize::from(headless),
            };
            scene
                .characters
                .push(self.draw_character(&p.look, &bones, [right, left], seen));
        }
        in_hands
    }

    /// Someone looking `look` with `bones` (the ragdoll's order) as the renderer draws them. An
    /// outfit not registered is drawn as the starting one (outfits change from G1.6 on, when
    /// wearables are items).
    pub fn character(&self, look: &Look, bones: &[Frame64]) -> Character {
        self.holding(look, bones, [Hold::Relaxed; 2])
    }

    /// Someone looking `look` with `bones` (the ragdoll's order), the hands held `hold` (right,
    /// left), as the renderer draws them.
    pub fn holding(&self, look: &Look, bones: &[Frame64], hold: [Hold; 2]) -> Character {
        self.draw_character(look, bones, hold, 0)
    }

    fn draw_character(
        &self,
        look: &Look,
        bones: &[Frame64],
        hold: [Hold; 2],
        seen: usize,
    ) -> Character {
        let start: Vec<String> = STARTING_OUTFIT.iter().map(|&w| w.to_owned()).collect();
        let outfit = (self.outfits.get(&look.outfit))
            .or_else(|| self.outfits.get(&start))
            .expect("the starting outfit is registered")[seen];
        let fingers = (self.hands.as_ref()).map_or_else(Vec::new, |h| h.pose(bones, hold));
        Character {
            outfit,
            bones: (self.bone_of.iter())
                .map(|source| match *source {
                    Source::Segment(s) => bones.get(s).copied(),
                    Source::Finger(f) => fingers.get(f).copied(),
                    Source::Shoulder(s) => Some(crate::animate::Upper::of(s).unturned(bones)),
                })
                .map(|b| b.unwrap_or(Frame64::IDENTITY))
                .collect(),
            colours: self.colours(look),
            material: Material::dielectric([1.0; 3], 0.8),
        }
    }

    /// The linear colours of `look`'s jacket, skin and hair: the player's colour laid on the
    /// jacket's grey at half strength, as the preview does; an index past a list its last.
    pub fn colours(&self, look: &Look) -> [[f32; 3]; 3] {
        let pick = |list: &[(String, creeer_art::colour::Srgb)], k: u8| {
            list.get(usize::from(k))
                .or(list.last())
                .map_or([0.5; 3], |(_, c)| c.linear())
        };
        let grey = creeer_art::colour::Srgb(JACKET_BASE).linear();
        let player = pick(&self.palette.players, look.colour);
        let jacket = std::array::from_fn(|i| grey[i] + (player[i] - grey[i]) * JACKET_STRENGTH);
        #[allow(clippy::cast_possible_truncation)] // colours to the GPU's f32
        let narrow = |c: [f64; 3]| c.map(|x| x as f32);
        [
            narrow(jacket),
            narrow(pick(&self.palette.skin, look.skin)),
            narrow(pick(&self.palette.hair, look.hair)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_art::model_skin::Part;

    fn part(piece: &str, region: &str) -> Part {
        Part {
            piece: piece.into(),
            region: region.into(),
            level: 0,
            first: 0,
            count: 3,
        }
    }

    #[test]
    fn first_person_hides_head_neck_and_headgear_but_keeps_body() {
        for (piece, region) in [
            ("body", "head"),
            ("body", "face"),
            ("body", "hair"),
            ("body", "neck"),
            ("goggles", "head"),
            ("jacket", "neck"),
        ] {
            assert!(
                !shown_first_person(&part(piece, region)),
                "{piece}:{region}"
            );
        }
        for (piece, region) in [
            ("jacket", "torso"),
            ("jacket", "forearm.R"),
            ("gloves", "hand.R"),
            ("boots", "foot.L"),
            ("base_layer", "torso"),
        ] {
            assert!(shown_first_person(&part(piece, region)), "{piece}:{region}");
        }
    }
}
