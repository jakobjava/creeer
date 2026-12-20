//! What a creative server hands a player (split from `items.rs` for the 400-line rule): a tool
//! key's tool, the axe a stone axe made as a player makes it.

use super::*;

impl ServerWorld {
    /// Avatar `by` takes catalogue tool `tool` into its hands, made as a real item
    /// from its recipe (W3-4: tools are items — the same `Item::Made` a player
    /// bounds, worn, broken, drawn and pocketed like any made tool; putting it
    /// away is `Drop`, so it lies in the world and never vanishes). Creative
    /// servers only, as the catalogue always was; in survival a player holds
    /// only what they made.
    pub(in crate::world) fn hand_tool(&mut self, by: EntityId, tool: u8) -> Result<(), String> {
        if !self.creative {
            return Err("no such tool to hand: make one".into());
        }
        let recipe = (self.tools.get(usize::from(tool)))
            .ok_or_else(|| format!("no tool {tool} ({} known)", self.tools.len()))?;
        let densities = self.items.densities.as_ref().ok_or("no materials")?;
        // A row that names its kit pieces hands the tool as a player makes it,
        // assembled through the one bind_split path (row data, LAWS 7).
        let item = match &recipe.kit_made {
            Some(k) => self.kit_tool(k)?,
            None => recipe.item(densities)?,
        };
        self.hands_free(by)?;
        self.put_in_hands(by, item)
    }

    /// The row's kit pieces (haft, head, binding by name) bound as a hand
    /// binding binds a head on: at the materials' own strengths, the lashing's
    /// pack friction pair named, never a silent default.
    fn kit_tool(&self, k: &creeer_sim::tools::KitMade) -> Result<Item, String> {
        let piece = |name: &str| match self.kit_named(name) {
            Some(Item::Piece(p, _)) => Ok(p),
            _ => Err(format!("the kit has no {name}")),
        };
        let (haft, head, binding) = (piece(&k.haft)?, piece(&k.head)?, piece(&k.binding)?);
        let densities = self.items.densities.as_ref().ok_or("no materials")?;
        // The head's edge is its shape's own (the kit makes it so, LAWS 4):
        // no recipe names a working end here.
        let strength = densities
            .strength(&binding.material)
            .ok_or("a binding of what?")?;
        let friction = densities
            .friction(&binding.material, &haft.material)
            .ok_or_else(|| {
                format!(
                    "no friction pair for {} on {}",
                    binding.material, haft.material
                )
            })?;
        let across = densities.across(&haft.material);
        let made = creeer_sim::making::bind_split(haft, head, binding, strength, across, friction)?;
        Ok(Item::Made(Box::new(made)))
    }
}
