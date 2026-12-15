//! The staked folio's world slots, built once per `(folio revision, stake origin,
//! sheet filter)` and shared by the per-frame chalk draw and the jig: both used to
//! rebuild every slot (fresh transforms, a cloned part name per member) on every
//! walking frame, several times over.

use crate::draft_site::Drafting;
use creeer_building::draft::WorldSlot;
use creeer_math::Frame64;

impl Drafting {
    /// The visible [`WorldSlot`]s for `origin`/`sheet`, from cache when the folio
    /// revision, origin and filter all match the last build.
    pub(crate) fn cached_slots(
        &self,
        origin: Frame64,
        sheet: Option<usize>,
    ) -> std::sync::Arc<Vec<WorldSlot>> {
        let key = (self.pad.revision(), origin, sheet);
        {
            let cache = self.slots_cache.borrow();
            if let Some((rev, org, sh, slots)) = cache.as_ref()
                && (*rev, *org, *sh) == key
            {
                return slots.clone();
            }
        }
        let slots = std::sync::Arc::new(self.pad.folio.world_slots(origin, sheet));
        *self.slots_cache.borrow_mut() = Some((key.0, key.1, key.2, slots.clone()));
        slots
    }
}
