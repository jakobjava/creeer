//! How the faces of a solid that is no wood are drawn (ADR-0169; `art-style.md` §6a): in its
//! material's token's surface, or its rock's own colour and pattern; and one nobody has worked on
//! yet with small bevels, as it was hewn or made.

use creeer_math::glam::Vec3;
use creeer_render::{Grain, MeshData, MeshVertex, parts, primitives};
use creeer_sim::items::kit::Densities;
use creeer_sim::solid::SolidBody;

/// What such a face is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    /// A palette token's surface.
    Token(u16),
    /// Its instance's colour with a pattern.
    Pattern(u8),
}

/// What the packs say of matter, read once.
pub(crate) fn densities() -> &'static Densities {
    static READ: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    READ.get_or_init(|| Densities::from_data(&crate::content::data()).unwrap_or_default())
}

impl Face {
    /// What `material`'s faces are drawn in.
    pub fn of(material: &str) -> Option<Self> {
        let d = densities();
        if let Some(coarse) = d.coarse_rock(material) {
            const STONE: u8 = 4; // (`surface.wgsl`'s `PATTERN_STONE`.)
            return Some(Self::Pattern(if coarse { parts::CRYSTALS } else { STONE }));
        }
        d.token(material)
            .and_then(crate::solid_view::token_index)
            .map(Self::Token)
    }

    fn worked(self, v: MeshVertex) -> MeshVertex {
        match self {
            Self::Token(token) => v.as_part(token, Grain::Sawn, None),
            Self::Pattern(pattern) => v.with_pattern(pattern),
        }
    }

    /// A vertex of such a face at `p` facing `n`.
    pub fn vertex(self, p: Vec3, n: Vec3) -> MeshVertex {
        self.worked(MeshVertex::plain(p.to_array(), n.to_array()))
    }

    /// `solid` as a block with its edges rounded, if it is a whole one.
    pub fn whole(self, solid: &SolidBody) -> Option<MeshData> {
        let cells = solid.cells();
        let [cell] = &*cells else { return None };
        let square = |f: &creeer_sim::solid::ConvexFace| f.normal.abs().max_element() > 1.0 - 1e-6;
        if cell.vertices.len() != 8
            || cell.faces.len() != 6
            || !solid.shaved.is_empty()
            || !cell.faces.iter().all(square)
        {
            return None;
        }
        let first = *cell.vertices.first()?;
        let (lo, hi) =
            (cell.vertices.iter()).fold((first, first), |(a, b), v| (a.min(*v), b.max(*v)));
        let (middle, scale) = ((lo + hi) * 0.5 - solid.grain_origin, (hi - lo).as_vec3());
        let (mut mesh, _) = primitives::box_levels().into_iter().nth(4)?;
        let bevel = primitives::part_bevel_radius(scale);
        for v in &mut mesh.vertices {
            let (p, n) = (Vec3::from(v.position), Vec3::from(v.normal));
            let at = p * scale + (n - 2.0 * p) * bevel;
            *v = self.vertex(middle.as_vec3() + at, n);
        }
        Some(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_math::glam::DVec3;
    use creeer_sim::solid::shapes;

    /// Each is drawn as what it is, and a whole block keeps its size with its edges rounded.
    #[test]
    fn stone_clay_and_hide_have_their_own_faces() {
        assert_eq!(Face::of("granite"), Some(Face::Pattern(parts::CRYSTALS)));
        assert_eq!(Face::of("chert"), Some(Face::Pattern(4)));
        for (material, token) in [
            ("clay_fired", "clay_fired"),
            ("leather", "leather"),
            ("char_cloth", "charcoal"),
            ("tin_white", "tin"),
        ] {
            let token = crate::solid_view::token_index(token).expect("a token");
            assert_eq!(Face::of(material), Some(Face::Token(token)), "{material}");
        }
        let half = DVec3::new(0.1, 0.05, 0.2);
        let cell = shapes::cell_box(DVec3::ZERO, half, creeer_sim::solid::FaceSurface::Natural);
        let block = SolidBody::from_cells(vec![cell.expect("a box")], "granite", 2650.0, None);
        let mesh = Face::Pattern(4).whole(&block).expect("a whole block");
        let most =
            (mesh.vertices.iter()).fold(Vec3::ZERO, |m, v| m.max(Vec3::from(v.position).abs()));
        assert!((most - half.as_vec3()).abs().max_element() < 1e-5, "{most}");
    }
}
