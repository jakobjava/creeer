//! The woodworking clearing is there to be played: everything lies still, apart, in walking
//! reach, and the bench's blank is still held.

use super::*;
use crate::play::scenes::terrain;

#[test]
fn the_clearing_lies_still_beside_the_bench() {
    let (mut w, site) = woodworking_world(terrain());
    let at = |w: &ServerWorld, id: EntityId| {
        let i = w.index(id).expect("still there");
        w.world.bodies[i].structure.position[0]
    };
    // A tool of up to 30 cm at rest on the ground is laid as the scatter's stones are, to be
    // taken like them (`world/laid.rs`): it is there under another id, where it was put.
    let put = |k: usize| site.cog.at(TOOLS[k].1, 0.0, TOOLS[k].2);
    let flat = |d: DVec3| d.reject_from(site.cog.up()).length();
    let mut things: Vec<(String, EntityId)> = Vec::new();
    for (k, (name, id)) in site.tools.iter().enumerate() {
        if w.index(*id).is_some() {
            things.push(((*name).to_owned(), *id));
        } else {
            let (laid, _) = w.laid_since(0);
            let lies = laid.iter().any(|l| flat(l.centre - put(k)) < 0.15);
            assert!(lies, "{name} is nowhere");
        }
    }
    things.extend((site.stock.iter().enumerate()).map(|(k, id)| (format!("stock {k}"), *id)));
    things.push(("blank".to_owned(), site.cog.slab));
    let before: Vec<DVec3> = things.iter().map(|(_, id)| at(&w, *id)).collect();
    for _ in 0..180 {
        w.step();
    }
    for ((name, id), was) in things.iter().zip(before) {
        let now = at(&w, *id);
        let moved = (now - was).length();
        assert!(moved < 0.03, "{name} moved {moved} m in three seconds");
        let away = flat(now - site.cog.ground);
        assert!(away < 2.6, "{name} lies {away} m from the bench");
    }
    let c = site.cog.slab_centre();
    let off = (at(&w, site.cog.slab) - site.cog.at(c.x, c.y, c.z)).length();
    assert!(
        off < 0.02,
        "the blank lies {off} m from its place on the bench"
    );
}
