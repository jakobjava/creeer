//! What a client is told of a solid that is worked while it waits to be told whole.

use crate::play::one_board::blank_world;
use crate::play::scenes::terrain;
use crate::replicate::Shapes;
use crate::session::Session;
use crate::world::ServerWorld;
use creeer_net::entity::EntityId;
use creeer_net::interest::Grid;
use creeer_net::message::{ServerMessage, from_bytes};

/// What waits to be sent, in its order.
fn waiting(s: &Session) -> Vec<ServerMessage> {
    (s.outbox.iter())
        .map(|q| from_bytes(&q.bytes).expect("a message"))
        .collect()
}

/// One round of `w` for `s`: this `cut` of `id`, and what else changed.
fn round(s: &mut Session, w: &ServerWorld, shapes: &mut Shapes, cut: Option<(EntityId, u32)>) {
    if let Some((id, revision)) = cut {
        s.solid_cut(id, revision, vec![0; 40]);
    }
    let at = (w.ids().iter().zip(&w.world.bodies)).map(|(id, b)| (*id, b.structure.position[0]));
    s.update_view(w, &Grid::new(at), shapes, 0);
}

/// Told whole again while cuts of it still wait, a solid comes with none of those after it: they
/// are in it. (Each was one it did not follow: the client threw the piece away and asked for it
/// anew, 40 times over, and drew none of the cuts meanwhile; 2026-12-26.)
#[test]
fn a_solid_told_whole_is_followed_by_none_of_the_cuts_it_has() {
    let (w, site) = blank_world(terrain());
    let (mut s, mut shapes) = (Session::default(), Shapes::default());
    let id = site.board;
    round(&mut s, &w, &mut shapes, None);
    assert!(s.has(id), "it is in view");
    for revision in 2..5 {
        round(&mut s, &w, &mut shapes, Some((id, revision)));
    }
    let cuts = |s: &Session| {
        (waiting(s).iter())
            .filter(|m| matches!(m, ServerMessage::SolidCut { entity, .. } if *entity == id))
            .count()
    };
    assert_eq!(cuts(&s), 3, "the cuts as they come");
    s.forget(id);
    round(&mut s, &w, &mut shapes, Some((id, 5)));
    let told = waiting(&s);
    let whole = told
        .iter()
        .filter(|m| matches!(m, ServerMessage::Spawn(e, _) if *e == id));
    assert_eq!((whole.count(), cuts(&s)), (1, 0), "whole, once, and no cut");
    round(&mut s, &w, &mut shapes, Some((id, 6)));
    assert_eq!(cuts(&s), 1, "the next one follows it");
}

/// Taken into hands and let go of again, a carved cog is not told whole: that its bearer has it now
/// goes at once, and not after half a second of its shape (2026-12-31, ADR-0167).
#[test]
fn what_is_taken_in_hand_is_not_told_whole_again() {
    let (w, site) = crate::play::one_board::cut_cog_world(terrain());
    let (mut s, mut shapes) = (Session::default(), Shapes::default());
    let id = site.board;
    round(&mut s, &w, &mut shapes, None);
    let size = |s: &Session| s.outbox.iter().map(|q| q.bytes.len()).sum::<usize>();
    let whole = size(&s);
    s.outbox.clear();
    s.matter(id, &w);
    round(&mut s, &w, &mut shapes, None);
    let told = waiting(&s);
    println!("{} bytes after {whole}", size(&s));
    assert!(
        matches!(told.as_slice(), [ServerMessage::Matter(e, _)] if *e == id),
        "{} messages",
        told.len()
    );
    assert!(size(&s) < 100, "{} bytes", size(&s));
}
