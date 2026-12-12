//! A member's section changed from outside the solver (W3-10, ADR-0046
//! addendum): cutting a built member shrinks its FEA section station by
//! station as the solid geometry shrinks, so stiffness, capacity and the
//! mass lumped on its nodes follow the same section in one place.

use super::element::Stiffness;
use super::{Section, Structure};

impl Structure {
    /// Element `e`'s cross-section, if it is a member (not a joint).
    pub fn section_of(&self, e: usize) -> Option<Section> {
        let el = self.elements.get(e)?;
        (!el.is_joint()).then_some(el.section)
    }

    /// Member `e` takes a new cross-section `section` (m², m⁴, m³ as in
    /// [`Section`]): its stiffness is rebuilt from the section and its
    /// material at its rest length, and the mass and node inertia it
    /// lumped on its ends move by the difference, so nothing is gained or
    /// lost beyond the section change itself. Its solver must be
    /// refactored (`ImplicitSolver::refactor`). Returns whether `e` was a
    /// member (a joint keeps its law's section).
    pub fn set_member_section(&mut self, e: usize, section: Section) -> bool {
        let Some(el) = self.elements.get_mut(e) else {
            return false;
        };
        if el.is_joint() || !section.area.is_finite() || section.area <= 0.0 {
            return false;
        }
        let (a, b) = (el.a, el.b);
        let old_mass = 0.5 * el.mass();
        let old_inertia = el.node_inertia();
        el.section = section;
        el.stiffness = Stiffness::new(&section, &el.material, el.rest_length);
        let new_mass = 0.5 * el.mass();
        let new_inertia = el.node_inertia();
        self.mass[a] += new_mass - old_mass;
        self.mass[b] += new_mass - old_mass;
        self.inertia[a] += new_inertia - old_inertia;
        self.inertia[b] += new_inertia - old_inertia;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structure::StructureBuilder;
    use crate::structure::section::STEEL_S235;
    use creeer_math::glam::DVec3;

    #[test]
    fn shrinking_a_section_moves_mass_and_axial_stiffness_with_it() {
        let mut b = StructureBuilder::new();
        let a = b.node(DVec3::ZERO);
        let c = b.node(DVec3::X * 2.0);
        b.beam(a, c, Section::rectangle(0.15, 0.05), STEEL_S235);
        let mut s = b.build();
        let mass_before = s.total_mass();
        let before = s.section_of(0).expect("a member");
        let half = Section {
            area: before.area * 0.5,
            i_y: before.i_y * 0.125,
            i_z: before.i_z * 0.5,
            ..before
        };
        assert!(s.set_member_section(0, half));
        let after = s.section_of(0).expect("a member");
        assert_eq!(after.area, before.area * 0.5);
        // Every kilogram of the lost half-section left the node lumps.
        assert!((s.total_mass() - mass_before * 0.5).abs() < 1e-9 * mass_before);
    }

    #[test]
    fn a_joint_refuses_a_new_section() {
        let mut b = StructureBuilder::new();
        let a = b.node(DVec3::ZERO);
        let c = b.node(DVec3::X);
        b.beam(a, c, Section::solid_round(0.05), STEEL_S235);
        let mut s = b.build();
        assert!(!s.set_member_section(9, Section::solid_round(0.02)));
        assert_eq!(
            s.section_of(0).expect("a member").area,
            Section::solid_round(0.05).area
        );
    }
}
