//! A structure coming apart heard from what the client is told (`sounds_breaks.rs`).

use super::*;

/// A ladder of `rungs` boards across two stringers 0.8 m apart, as a deck is.
fn deck(rungs: u32) -> Frame {
    let mut nodes = Vec::new();
    let mut members = Vec::new();
    for k in 0..rungs {
        let x = 0.25 * f64::from(k);
        nodes.extend([DVec3::new(x, 0.0, 0.0), DVec3::new(x, 0.0, 0.8)]);
        members.push([2 * k, 2 * k + 1]);
        if k > 0 {
            members.extend([[2 * k - 2, 2 * k], [2 * k - 1, 2 * k + 1]]);
        }
    }
    let radii = vec![0.05; members.len()];
    let boxes = vec![None; members.len()];
    Frame {
        nodes,
        members,
        radius: 0.05,
        radii,
        boxes,
    }
}

/// One board: a piece.
fn board() -> Frame {
    Frame {
        nodes: vec![DVec3::ZERO, DVec3::new(0.0, 0.0, 0.8)],
        members: vec![[0, 1]],
        radius: 0.04,
        radii: vec![0.04],
        boxes: vec![None],
    }
}

const AT: Pose = (DVec3::new(10.0, 0.0, 0.0), DQuat::IDENTITY);

/// A frame with structures only in view: what cracks (no lone piece among it).
fn step(
    apart: &mut Apart,
    now: &[(EntityId, &Frame, Option<Pose>)],
    told: &HashSet<EntityId>,
    clock: f64,
) -> Vec<Crack> {
    let (cracks, lone) = apart.step((now, &[]), told, clock);
    assert!(lone.is_empty());
    cracks
}

#[test]
fn a_deck_coming_apart_cracks_its_lost_member_and_each_piece() {
    let mut apart = Apart::default();
    let none = HashSet::new();
    let whole = deck(4);
    assert!(step(&mut apart, &[(EntityId(1), &whole, Some(AT))], &none, 0.0).is_empty());
    // Two boards pulled off as pieces, the rest a smaller deck.
    let rest = deck(2);
    let off = (DVec3::new(10.5, -0.1, 0.0), DQuat::IDENTITY);
    let off2 = (DVec3::new(10.75, -0.2, 0.0), DQuat::IDENTITY);
    let (b, c) = (board(), board());
    let now = [
        (EntityId(1), &rest, Some(AT)),
        (EntityId(2), &b, Some(off)),
        (EntityId(3), &c, Some(off2)),
    ];
    let cracks = step(&mut apart, &now, &none, 0.1);
    let ids: Vec<EntityId> = cracks.iter().map(|c| c.id).collect();
    assert_eq!(ids, [EntityId(1), EntityId(2), EntityId(3)], "{cracks:?}");
    // The deck's crack is a member it no longer has, as it was; each piece's its board.
    assert_eq!(cracks[0].frame, whole);
    assert_eq!((cracks[1].member, cracks[1].pose), (0, off));
    // Heard once.
    assert!(step(&mut apart, &now, &none, 0.2).is_empty());
}

#[test]
fn a_board_come_loose_as_a_body_of_its_own_cracks_as_itself() {
    let mut apart = Apart::default();
    let none = HashSet::new();
    let whole = deck(4);
    let far = DVec3::new(40.0, 0.0, 0.0);
    // A loose body far off is in view from the start.
    let start = [(EntityId(9), Some(far))];
    apart.step((&[(EntityId(1), &whole, Some(AT))], &start), &none, 0.0);
    // The deck loses its last board; it comes as a lone piece (placed a frame later), and
    // another loose body comes into view far off.
    let rest = deck(3);
    let now = [(EntityId(1), &rest, Some(AT))];
    let lone = [
        (EntityId(9), Some(far)),
        (EntityId(4), None),
        (EntityId(5), Some(far)),
    ];
    let (cracks, pieces) = apart.step((&now, &lone), &none, 0.1);
    assert_eq!((cracks.len(), pieces.len()), (1, 0));
    let off = DVec3::new(10.75, -0.3, 0.4);
    let lone = [
        (EntityId(9), Some(far)),
        (EntityId(4), Some(off)),
        (EntityId(5), Some(far)),
    ];
    let (cracks, pieces) = apart.step((&now, &lone), &none, 0.2);
    assert_eq!((cracks.len(), pieces), (0, vec![EntityId(4)]));
    assert_eq!(
        apart.step((&now, &lone), &none, 0.3),
        (Vec::new(), Vec::new())
    );
}

#[test]
fn a_structure_coming_into_view_is_not_heard() {
    let mut apart = Apart::default();
    let none = HashSet::new();
    let whole = deck(3);
    step(&mut apart, &[(EntityId(1), &whole, Some(AT))], &none, 0.0);
    // A board 20 m off comes into view, its pose a frame later: no crack, now or after.
    let b = board();
    let far = (DVec3::new(30.0, 0.0, 0.0), DQuat::IDENTITY);
    let first = [(EntityId(1), &whole, Some(AT)), (EntityId(5), &b, None)];
    let mut cracks = step(&mut apart, &first, &none, 0.1);
    for k in 2..40 {
        let now = [
            (EntityId(1), &whole, Some(AT)),
            (EntityId(5), &b, Some(far)),
        ];
        cracks.extend(step(&mut apart, &now, &none, 0.1 * f64::from(k)));
    }
    assert!(cracks.is_empty(), "{cracks:?}");
}

#[test]
fn what_came_into_view_with_a_structure_is_not_its_piece() {
    // On joining, a loose board beside the deck is seen with it; the deck then loses a board.
    let mut apart = Apart::default();
    let none = HashSet::new();
    let (whole, b) = (deck(4), board());
    let off = (DVec3::new(10.5, -0.1, 0.0), DQuat::IDENTITY);
    let start = [
        (EntityId(1), &whole, Some(AT)),
        (EntityId(2), &b, Some(off)),
    ];
    assert!(step(&mut apart, &start, &none, 0.0).is_empty());
    let rest = deck(3);
    let now = [(EntityId(1), &rest, Some(AT)), (EntityId(2), &b, Some(off))];
    let cracks = step(&mut apart, &now, &none, 0.1);
    let ids: Vec<EntityId> = cracks.iter().map(|c| c.id).collect();
    assert_eq!(ids, [EntityId(1)]);
}

#[test]
fn a_piece_told_before_the_change_it_came_of_is_heard_when_the_change_comes() {
    let mut apart = Apart::default();
    let none = HashSet::new();
    let whole = deck(4);
    step(&mut apart, &[(EntityId(1), &whole, Some(AT))], &none, 0.0);
    let b = board();
    let off = (DVec3::new(10.5, -0.1, 0.0), DQuat::IDENTITY);
    let before = [
        (EntityId(1), &whole, Some(AT)),
        (EntityId(2), &b, Some(off)),
    ];
    assert!(
        step(&mut apart, &before, &none, 0.1).is_empty(),
        "not yet a piece"
    );
    let rest = deck(3);
    let after = [(EntityId(1), &rest, Some(AT)), (EntityId(2), &b, Some(off))];
    let later = step(&mut apart, &after, &none, 0.5);
    let ids: Vec<EntityId> = later.iter().map(|c| c.id).collect();
    assert_eq!(ids, [EntityId(1), EntityId(2)]);
}

#[test]
fn a_structure_whose_breaks_were_told_is_not_guessed_at() {
    let none = HashSet::new();
    let told = HashSet::from([EntityId(1)]);
    let whole = deck(4);
    let (rest, b) = (deck(2), board());
    let off = (DVec3::new(10.5, -0.1, 0.0), DQuat::IDENTITY);
    let now = [(EntityId(1), &rest, Some(AT)), (EntityId(2), &b, Some(off))];
    // Told as it changes, or told a frame before (the change is what was told).
    let mut apart = Apart::default();
    step(&mut apart, &[(EntityId(1), &whole, Some(AT))], &none, 0.0);
    assert!(step(&mut apart, &now, &told, 0.1).is_empty());
    let mut apart = Apart::default();
    step(&mut apart, &[(EntityId(1), &whole, Some(AT))], &told, 0.0);
    assert!(step(&mut apart, &now, &none, 0.1).is_empty());
}

#[test]
fn a_lone_node_left_has_no_member_to_crack() {
    let lone = Frame {
        nodes: vec![DVec3::ZERO],
        members: Vec::new(),
        radius: 0.0,
        radii: Vec::new(),
        boxes: Vec::new(),
    };
    assert_eq!(largest(&lone), None);
    assert_eq!(largest(&deck(2)), Some(0));
}
