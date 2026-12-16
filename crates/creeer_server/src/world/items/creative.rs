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
        // The axe is a stone axe made as a player makes it (the user, 2026-12-11).
        let item = if recipe.name == "axe" {
            self.stone_axe()?
        } else {
            recipe.item(densities)?
        };
        self.hands_free(by)?;
        self.put_in_hands(by, item)
    }

    /// A stone axe as a player makes it: the kit's chert flake (with knapping's edge) bound into
    /// the split end of its haft with its bast strip, at the materials' own strengths, as
    /// `bind` binds a head on.
    fn stone_axe(&self) -> Result<Item, String> {
        let piece = |name: &str| match self.kit_named(name) {
            Some(Item::Piece(p, _)) => Ok(p),
            _ => Err(format!("the kit has no {name}")),
        };
        let (haft, mut flake, bast) = (
            piece("axe haft")?,
            piece("chert flake")?,
            piece("bast strip")?,
        );
        let densities = self.items.densities.as_ref().ok_or("no materials")?;
        // The kit flake's edge, as a chipped margin leaves it: along its
        // long side, as sharp as the rock's grain lets it be.
        let grain = densities
            .breaks(&flake.material)
            .ok_or("the flake is no rock")?
            .grain;
        flake.edge = Some(creeer_sim::items::Edge {
            angle: creeer_sim::making::FLAKE_ANGLE,
            length: flake.form.extents()[0],
            radius: (0.5 * grain).max(1e-9),
        });
        let strength = densities
            .strength(&bast.material)
            .ok_or("a binding of what?")?;
        // The lashing's friction pair, from the packs, as a hand binding resolves
        // it: no pair, no binding — named, never a silent default.
        let friction = densities
            .friction(&bast.material, &haft.material)
            .ok_or_else(|| {
                format!(
                    "no friction pair for {} on {}",
                    bast.material, haft.material
                )
            })?;
        let across = densities.across(&haft.material);
        let made = creeer_sim::making::bind_split(haft, flake, bast, strength, across, friction)?;
        Ok(Item::Made(Box::new(made)))
    }
}
