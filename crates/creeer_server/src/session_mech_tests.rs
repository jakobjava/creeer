//! The mech-state send decision (mech #13): a transition to empty must not ride the
//! droppable channel exactly once.
use crate::session_mech::{MechSend, mech_send};

#[test]
fn empty_mech_state_is_not_a_one_shot() {
    // While machines exist the state rides unreliable and self-heals next tick.
    assert_eq!(mech_send(true, 7, 7), MechSend::Unreliable);
    assert_eq!(mech_send(true, 3, 7), MechSend::Unreliable);
    // Removing the last part bumps the revision once and the world goes inactive:
    // that single update must ride the reliable channel (a dropped unreliable packet
    // would otherwise leave a ghost machine on the client forever).
    assert_eq!(mech_send(false, 7, 8), MechSend::Reliable);
    // Once the reliable empty state is sent, nothing more rides until the next change.
    assert_eq!(mech_send(false, 8, 8), MechSend::Skip);
    // A late joiner whose world already went empty hears it reliably too.
    assert_eq!(mech_send(false, 0, 5), MechSend::Reliable);
    // And building again resumes the per-tick unreliable stream.
    assert_eq!(mech_send(true, 8, 9), MechSend::Unreliable);
}
