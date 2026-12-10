//! The meshes things are drawn with (G2.11, ADR-0041): each wooden token's worked round part and
//! sawn board, each species' log, deadwood and stones, registered once from the palette and the
//! species (`creeer_render::parts`), found by what a thing is made of.

use creeer_art::Palette;
use creeer_art::palette::{Group, Pattern};
use creeer_render::parts::{self, Faces};
use creeer_render::{Grain, MeshArena, MeshId};
use std::collections::BTreeMap;

/// The token a log's cut ends and a stump are drawn in (`art-style.md` §3.4).
const CUT: &str = "wood_cut";
/// The token deadwood lying about is drawn in: old, greyed wood.
const DEADWOOD: &str = "timber_weathered";
/// The token built members are drawn in, until the frame tells their wood (ADR-0041, Limits).
const BUILT: &str = "timber";
/// The stone pattern's number in the shader (`surface.wgsl`'s `PATTERN_STONE`).
const STONE: u8 = 4;

/// Pre-generated whole-tree procedural variant meshes (3 matched LODs of wood + foliage).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeVariantMeshes {
    pub ref_dbh: f32,
    pub ref_height: f32,
    pub wood: [MeshId; creeer_render::tree_mesh::TREE_LODS],
    pub foliage: [MeshId; creeer_render::tree_mesh::TREE_LODS],
}

/// The things' meshes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartMeshes {
    /// Each wooden token's part worked round (a pole, a haft) and sawn (a board, a beam).
    round: BTreeMap<u16, MeshId>,
    board: BTreeMap<u16, MeshId>,
    /// Each species' log (by its index in the forest): its bark and marks on its side, cut wood
    /// on its ends; and its felled-branch foliage clusters: [clump, tier] × distance LOD.
    logs: Vec<MeshId>,
    foliage: Vec<[[MeshId; creeer_render::tree_mesh::TREE_LODS]; 2]>,
    /// Each species' procedural whole-tree variants (fluted trunks + branches + botanical cards).
    trees: Vec<Vec<TreeVariantMeshes>>,
    /// A dead branch lying about (and its palette colour so picked-up sticks stay weathered).
    pub deadwood: Option<MeshId>,
    deadwood_colour: [u8; 3],
    /// A built structure's member (`part_view::Made::Built`): `timber` worked round, and sawn
    /// (a broken board's piece, `part_fit.rs`).
    pub built: Option<MeshId>,
    pub built_board: Option<MeshId>,
    /// A stone, in its instance's colour (its rock's), speckled; and a coarse-grained rock's,
    /// with its crystals (granite's, G2.11 L2).
    pub stone: Option<MeshId>,
    pub coarse_stone: Option<MeshId>,
    /// A block of solid rock, dressed (a granite block, a test weight: fine and coarse-grained),
    /// and a filled sack (loose ground held in a block's shape), each in its instance's colour
    /// with its pattern (G2.11 L2).
    pub dressed: Option<[MeshId; 2]>,
    pub sack: Option<MeshId>,
    /// The colour a sack's cloth is drawn in: `plastic`'s, woven polypropylene, until the palette
    /// has a sacking token (the user's approval).
    pub cloth: [u8; 3],
    /// The materials' tokens by their colour (an item's colour is its material's token's: what
    /// it is made of shows, `creeer_sim::items::kit::Densities::colour`).
    materials: Vec<([u8; 3], u16)>,
    /// The rocks by their colour ([`Rock`]).
    rocks: Vec<([u8; 3], Rock)>,
    /// The woods' densities (kg/m³): a wooden block of none of them is hollow, a crate.
    woods: Vec<f64>,
}

/// What a rock is, as drawn: loose ground (soil, gravel, mud: it keeps a block's shape only in a
/// sack), and coarse-grained (its crystals a millimetre or more across, seen up close).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rock {
    pub loose: bool,
    pub coarse: bool,
}

/// The token a sack's cloth is drawn in (see `PartMeshes::cloth`).
const CLOTH: &str = "plastic";
/// The patterns of `surface.wgsl` (`PATTERN_FABRIC`).
const FABRIC: u8 = 5;
/// A rock's grains from which they are seen as crystals (m).
const COARSE: f64 = 0.001;
/// A wooden block at least this thick every way (m) is a box, not sawn timber.
pub const CRATE_THICK: f64 = 0.2;

impl PartMeshes {
    /// Registers the meshes of `palette`'s wooden tokens and of `species` in `arena`.
    pub fn register(
        arena: &mut MeshArena,
        palette: &Palette,
        species: &[creeer_sim::trees::Species],
    ) -> Self {
        let mut out = Self::default();
        let index = |name: &str| palette.index(name).and_then(|k| u16::try_from(k).ok());
        for (k, t) in palette.tokens.iter().enumerate() {
            let Ok(k) = u16::try_from(k) else { continue };
            if t.pattern == Pattern::Wood {
                out.round.insert(
                    k,
                    arena.add_levels(&parts::cylinder(Faces::round(k)), round()),
                );
                out.board.insert(
                    k,
                    arena.add_levels(&parts::board(k), creeer_render::mesh::Round::Box),
                );
            }
            if let (Group::Material, Some(colour)) = (t.group, t.shade.fixed()) {
                out.materials.push((colour.0, k));
            }
        }
        let cut = index(CUT);
        for s in species.iter() {
            let bark_tok = index(&s.tokens.bark);
            let marks_tok = s.tokens.marks.as_deref().and_then(index);
            let leaves_tok = index(&s.tokens.leaves);
            let log = bark_tok.zip(cut).map(|(bark, cut)| {
                arena.add_levels(&parts::cylinder(Faces::log(bark, cut, marks_tok)), round())
            });
            if let Some(log) = log.or_else(|| out.logs.first().copied()) {
                out.logs.push(log);
            }
            // Felled-branch foliage: the standing builder's spray clusters (clump and tier
            // layouts), one mesh per distance LOD — the same cards a standing crown wears.
            let spec = bark_tok
                .zip(leaves_tok)
                .map(|(bt, lt)| crate::tree_draw::tree_spec(s, bt, marks_tok, lt));
            let leaves = spec.map(|sp| {
                use creeer_render::tree_mesh::CrownProfile;
                let mut clump_spec = sp;
                clump_spec.profile = CrownProfile::Ellipsoid;
                let mut tier_spec = sp;
                tier_spec.profile = CrownProfile::Cone;
                [
                    creeer_render::tree_foliage::build_clusters(&clump_spec, 0xC10B),
                    creeer_render::tree_foliage::build_clusters(&tier_spec, 0x71E2),
                ]
                .map(|levels| levels.each_ref().map(|m| arena.add(m)))
            });
            if let Some(leaves) = leaves.or_else(|| out.foliage.first().copied()) {
                out.foliage.push(leaves);
            }
            let variants = spec
                .map(|spec| {
                    // The six archetypes are the sim skeleton's variants, converted once.
                    let items: Vec<(u64, creeer_render::tree_mesh::SkeletonData)> = (0..6u8)
                        .map(|v| crate::tree_draw::variant_skeleton(s, v))
                        .collect();
                    creeer_render::tree_mesh::build_variants(&spec, &items)
                        .into_iter()
                        .map(|v| TreeVariantMeshes {
                            ref_dbh: v.ref_dbh,
                            ref_height: v.ref_height,
                            wood: v.wood.each_ref().map(|m| arena.add(m)),
                            foliage: v.foliage.each_ref().map(|m| arena.add(m)),
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            out.trees.push(variants);
        }
        out.deadwood = index(DEADWOOD).map(|t| {
            let faces = Faces {
                side: (t, Grain::Bark),
                ends: (t, Grain::Round),
                marks: None,
            };
            arena.add_levels(&parts::cylinder(faces), round())
        });
        out.deadwood_colour = palette
            .token(DEADWOOD)
            .and_then(|t| t.shade.fixed())
            .map_or([0x5e, 0x4f, 0x3f], |c| c.0);
        out.built = index(BUILT).and_then(|t| out.round.get(&t).copied());
        out.built_board = index(BUILT).and_then(|t| out.board.get(&t).copied());
        out.stone = Some(arena.add_levels(
            &parts::patterned_sphere(STONE),
            creeer_render::mesh::Round::Sphere,
        ));
        out.coarse_stone = Some(arena.add_levels(
            &parts::patterned_sphere(parts::CRYSTALS),
            creeer_render::mesh::Round::Sphere,
        ));
        out.dressed = Some([STONE, parts::CRYSTALS].map(|pattern| {
            arena.add_levels(
                &parts::patterned_box(pattern),
                creeer_render::mesh::Round::Box,
            )
        }));
        out.sack = Some(arena.add_levels(&parts::sack(FABRIC), creeer_render::mesh::Round::Sphere));
        out.cloth = (palette.token(CLOTH))
            .and_then(|t| t.shade.fixed())
            .map_or([0xd8, 0xd2, 0xc4], |c| c.0);
        out
    }

    /// What the rocks and woods of `rocks` and `materials` are, for telling what a block is.
    #[must_use]
    pub fn with_matter(
        mut self,
        rocks: &creeer_terrain::geology::rocks::RockTable,
        materials: &creeer_materials::MaterialTable,
    ) -> Self {
        use creeer_terrain::geology::rocks::Strength;
        self.rocks = (rocks.rocks.iter())
            .map(|r| {
                let rock = Rock {
                    loose: matches!(r.strength, Strength::Loose { .. }),
                    coarse: r.breaks.is_some_and(|b| b.grain >= COARSE),
                };
                (r.color, rock)
            })
            .collect();
        self.woods = (materials.all().iter())
            .filter(|m| m.kind == creeer_materials::engineering::Kind::Wood)
            .map(|m| m.density)
            .collect();
        self
    }

    /// What the rock coloured `colour` is, if it is a rock's colour.
    pub fn rock(&self, colour: [u8; 3]) -> Option<Rock> {
        (self.rocks.iter())
            .find(|(c, _)| *c == colour)
            .map(|(_, rock)| *rock)
    }

    /// A lump of the rock coloured `colour` (a stone, a boulder): with its crystals if it is
    /// coarse-grained.
    pub fn lump_of(&self, colour: [u8; 3]) -> Option<MeshId> {
        match self.rock(colour) {
            Some(Rock { coarse: true, .. }) => self.coarse_stone,
            _ => self.stone,
        }
    }

    /// A block of the rock coloured `colour`: a sack of loose ground, else dressed stone.
    pub fn block_of(&self, colour: [u8; 3]) -> Option<MeshId> {
        let rock = self.rock(colour)?;
        if rock.loose {
            return self.sack;
        }
        self.dressed.map(|d| d[usize::from(rock.coarse)])
    }

    /// Whether `mesh` is drawn in its instance's own colour with its pattern: a stone, a dressed
    /// block, a sack.
    pub fn plain(&self, mesh: MeshId) -> bool {
        let dressed = self.dressed.map_or([None; 2], |d| d.map(Some));
        [
            self.stone,
            self.coarse_stone,
            self.sack,
            dressed[0],
            dressed[1],
        ]
        .contains(&Some(mesh))
    }

    /// Whether a wooden block of `half` extents and `mass` (kg; 0 unknown) is hollow, a box of
    /// boards about a space, empty or holding something (the kit's load crate). A solid one
    /// weighs its volume at its wood's density, so a mass none of the woods' gives (within 1 %)
    /// is hollow (the load crate: 18 kg for 0.2 m³, 90 kg/m³ empty, 2,090 full). So is a block
    /// at least [`CRATE_THICK`] thick every way, whatever it weighs: timber is sawn long, never
    /// as thick as that every way (the load crate holding four granite blocks weighs as fresh
    /// bast, 600 kg/m³).
    pub fn hollow(&self, half: creeer_math::glam::DVec3, mass: f64) -> bool {
        let volume = 8.0 * half.x * half.y * half.z;
        let unlike = |d: &f64| (mass / (volume * d) - 1.0).abs() > 0.01;
        2.0 * half.min_element() >= CRATE_THICK
            || (mass > 0.0
                && volume > 0.0
                && !self.woods.is_empty()
                && self.woods.iter().all(unlike))
    }

    /// The token of the material whose colour is `colour`, if one is.
    pub fn material(&self, colour: [u8; 3]) -> Option<u16> {
        (self.materials.iter())
            .find(|(c, _)| *c == colour)
            .map(|(_, t)| *t)
    }

    /// A round part of the wooden material coloured `colour`, if it is one.
    pub fn round_of(&self, colour: [u8; 3]) -> Option<MeshId> {
        if colour == self.deadwood_colour {
            return self.deadwood;
        }
        self.round.get(&self.material(colour)?).copied()
    }

    /// A sawn part of the wooden material coloured `colour`, if it is one.
    pub fn board_of(&self, colour: [u8; 3]) -> Option<MeshId> {
        self.board.get(&self.material(colour)?).copied()
    }

    /// Species `k`'s log.
    pub fn log(&self, k: usize) -> Option<MeshId> {
        self.logs.get(k).copied()
    }

    /// Species `k`'s felled-branch foliage cluster of shape `mass` at distance LOD `lod`:
    /// the standing crown builder's cards, chosen by distance exactly as standing trees are.
    pub fn foliage(&self, k: usize, mass: crate::tree_draw::Mass, lod: u8) -> Option<MeshId> {
        use crate::tree_draw::Mass;
        let [clump, tier] = *self.foliage.get(k)?;
        let lod = (usize::from(lod)).min(creeer_render::tree_mesh::TREE_LODS - 1);
        Some(match mass {
            Mass::Clump => clump[lod],
            Mass::Tier => tier[lod],
        })
    }

    /// Species `k`'s procedural whole-tree variant meshes.
    pub fn tree_variants(&self, k: usize) -> Option<&[TreeVariantMeshes]> {
        self.trees.get(k).map(Vec::as_slice)
    }
}

/// The packs' things' meshes registered in `arena` (none if the palette does not load).
pub fn from_packs(arena: &mut MeshArena) -> PartMeshes {
    let data = crate::content::data();
    let species = creeer_sim::trees::species::load(&data).unwrap_or_default();
    let meshes = crate::models::palette().map_or_else(PartMeshes::default, |palette| {
        PartMeshes::register(arena, &palette, &species)
    });
    let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&data);
    let materials = creeer_materials::MaterialTable::from_data(&data);
    match (rocks, materials) {
        (Ok(rocks), Ok(materials)) => meshes.with_matter(&rocks, &materials),
        _ => meshes,
    }
}

fn round() -> creeer_render::mesh::Round {
    creeer_render::mesh::Round::Cylinder
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The base pack's timber is found by its colour, as items are told; each species has its
    /// log; and no two materials share a colour (else one would be drawn as the other).
    #[test]
    fn things_find_their_meshes_by_what_they_are_made_of() {
        let data = creeer_data::Data::base();
        let palette = Palette::from_data(&data).expect("the palette");
        let species = creeer_sim::trees::species::load(&data).expect("the species");
        let mut arena = MeshArena::default();
        let meshes = PartMeshes::register(&mut arena, &palette, &species);
        let timber = palette.token("timber").and_then(|t| t.shade.fixed());
        let timber = timber.expect("timber's colour").0;
        assert!(meshes.round_of(timber).is_some() && meshes.board_of(timber).is_some());
        assert_eq!(meshes.logs.len(), species.len());
        assert!(meshes.deadwood.is_some() && meshes.stone.is_some());
        assert_eq!(meshes.built, meshes.round_of(timber));
        let granite = [0xc4, 0xa1, 0x94];
        assert!(
            meshes.round_of(granite).is_none(),
            "a rock is no material token"
        );
        let colours: std::collections::BTreeSet<[u8; 3]> =
            meshes.materials.iter().map(|m| m.0).collect();
        assert_eq!(colours.len(), meshes.materials.len());
    }

    /// Gravel is loose ground, granite solid rock; the kit's load crate (800 × 500 × 500 mm,
    /// 18 kg empty, 25.5 kg a granite block put in) is hollow at every fill, a sleeper (1.2 m ×
    /// 100 × 150 mm of spruce) solid, a box as thin as a sleeper hollow by its mass
    /// (`data/kit.ron`, `data/materials/engineering.ron`).
    #[test]
    fn rocks_and_crates_are_told_by_what_they_weigh() {
        let data = creeer_data::Data::base();
        let palette = Palette::from_data(&data).expect("the palette");
        let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&data).expect("rocks");
        let materials = creeer_materials::MaterialTable::from_data(&data).expect("materials");
        let meshes = PartMeshes::register(&mut MeshArena::default(), &palette, &[])
            .with_matter(&rocks, &materials);
        let colour = |name| rocks.rocks[usize::from(rocks.rock(name).expect(name))].color;
        let rock = |name| meshes.rock(colour(name)).expect(name);
        assert!(rock("gravel").loose && !rock("granite").loose);
        assert!(rock("granite").coarse && !rock("basalt").coarse && !rock("gravel").coarse);
        assert_eq!(meshes.rock([0xc8, 0xa1, 0x6a]), None, "timber is no rock");
        assert_eq!(meshes.block_of(colour("gravel")), meshes.sack);
        assert_ne!(
            meshes.block_of(colour("granite")),
            meshes.block_of(colour("basalt"))
        );
        assert_eq!(meshes.lump_of(colour("granite")), meshes.coarse_stone);
        let half = creeer_math::glam::DVec3::new(0.4, 0.25, 0.25);
        for blocks in 0..=16 {
            let mass = 18.0 + 25.5 * f64::from(blocks);
            assert!(meshes.hollow(half, mass), "{blocks} blocks in it");
        }
        let sleeper = creeer_math::glam::DVec3::new(0.6, 0.05, 0.075);
        let volume = 8.0 * 0.6 * 0.05 * 0.075;
        assert!(!meshes.hollow(sleeper, volume * 420.0), "solid spruce");
        assert!(!meshes.hollow(sleeper, 0.0), "unknown");
        assert!(meshes.hollow(sleeper, volume * 90.0), "a thin box");
        assert!(meshes.dressed.is_some() && meshes.sack.is_some());
    }
    /// Felled crowns wear the standing builder's clusters at the distance LOD: every
    /// species has clump and tier clusters at all three LODs (distinct meshes), and the
    /// LOD bands are the standing trees' cross-fade midpoints.
    #[test]
    fn felled_foliage_has_standing_clusters_at_every_lod() {
        use crate::tree_draw::{Mass, lod_for_distance};
        let data = creeer_data::Data::base();
        let palette = Palette::from_data(&data).expect("the palette");
        let species = creeer_sim::trees::species::load(&data).expect("the species");
        let meshes = PartMeshes::register(&mut MeshArena::default(), &palette, &species);
        for k in 0..species.len() {
            for mass in [Mass::Clump, Mass::Tier] {
                let ids: Vec<_> = (0..3u8)
                    .map(|lod| meshes.foliage(k, mass, lod).expect("cluster"))
                    .collect();
                assert_ne!(ids[0], ids[1], "species {k}: lod0/lod1 differ");
                assert_ne!(ids[1], ids[2], "species {k}: lod1/lod2 differ");
            }
        }
        assert_eq!(lod_for_distance(0.0), 0);
        assert_eq!(lod_for_distance(40.9), 0);
        assert_eq!(lod_for_distance(41.0), 1);
        assert_eq!(lod_for_distance(91.9), 1);
        assert_eq!(lod_for_distance(92.0), 2);
        assert_eq!(lod_for_distance(500.0), 2);
    }
}
