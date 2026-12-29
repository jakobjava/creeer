//! A member's section changed from outside the solver (W3-10, ADR-0046
//! addendum): cutting a built member shrinks its FEA section station by
//! station as the solid geometry shrinks, so stiffness, capacity and the
//! mass lumped on its nodes follow the same section in one place.

use super::element::Stiffness;
use super::{Section, Structure};

impl Structure {
    /// Each member's end nodes, a radius to draw it with, and whether it is broken.
    pub fn members(&self) -> Vec<(usize, usize, f64, bool)> {
        self.elements
            .iter()
            .map(|e| {
                (
                    e.a,
                    e.b,
                    e.section.extent[0].max(e.section.extent[1]),
                    e.broken,
                )
            })
            .collect()
    }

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
        self.set_member_section_with_mass(e, section, None)
    }

    /// Like [`Self::set_member_section`], separating the structural governing
    /// `section` (e.g. the leanest notched slice, governing stiffness and
    /// capacity) from the true integrated member mass `mass_kg` (kg). When
    /// `mass_kg` is `None`, mass follows `density * section.area * length`.
    pub fn set_member_section_with_mass(
        &mut self,
        e: usize,
        section: Section,
        mass_kg: Option<f64>,
    ) -> bool {
        let Some(el) = self.elements.get_mut(e) else {
            return false;
        };
        if el.is_joint()
            || !section.area.is_finite()
            || section.area <= 0.0
            || mass_kg.is_some_and(|m| !m.is_finite() || m <= 0.0)
        {
            return false;
        }
        let (a, b) = (el.a, el.b);
        let old_mass = 0.5 * el.mass();
        let old_inertia = el.node_inertia();
        el.section = section;
        el.mass_kg = mass_kg;
        el.stiffness = Stiffness::new(&section, &el.material, el.rest_length);
        let new_mass = 0.5 * el.mass();
        let new_inertia = el.node_inertia();
        self.mass[a] += new_mass - old_mass;
        self.mass[b] += new_mass - old_mass;
        self.inertia[a] += new_inertia - old_inertia;
        self.inertia[b] += new_inertia - old_inertia;
        true
    }

    /// Updates member `e`'s true integrated mass (kg) without changing its
    /// governing section or stiffness, adjusting end-node masses and inertias
    /// by the difference. Its solver must be refactored.
    pub fn set_member_mass(&mut self, e: usize, mass_kg: f64) -> bool {
        let Some(el) = self.elements.get_mut(e) else {
            return false;
        };
        if el.is_joint() || !mass_kg.is_finite() || mass_kg <= 0.0 {
            return false;
        }
        let (a, b) = (el.a, el.b);
        let old_mass = 0.5 * el.mass();
        let old_inertia = el.node_inertia();
        el.mass_kg = Some(mass_kg);
        let new_mass = 0.5 * el.mass();
        let new_inertia = el.node_inertia();
        self.mass[a] += new_mass - old_mass;
        self.mass[b] += new_mass - old_mass;
        self.inertia[a] += new_inertia - old_inertia;
        self.inertia[b] += new_inertia - old_inertia;
        true
    }

    /// Restores member `e`'s cached integrated mass (kg) after loading a
    /// save whose node `mass` and `inertia` arrays already carry that mass.
    /// Does not modify node masses or inertias.
    pub fn restore_member_mass(&mut self, e: usize, mass_kg: f64) -> bool {
        let Some(el) = self.elements.get_mut(e) else {
            return false;
        };
        if el.is_joint() || !mass_kg.is_finite() || mass_kg <= 0.0 {
            return false;
        }
        el.mass_kg = Some(mass_kg);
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
    fn explicit_mass_decouples_governing_section_from_node_mass() {
        let mut b = StructureBuilder::new();
        let a = b.node(DVec3::ZERO);
        let c = b.node(DVec3::X * 2.0);
        b.beam(a, c, Section::rectangle(0.15, 0.05), STEEL_S235);
        let mut s = b.build();
        let mass_before = s.total_mass();
        let before = s.section_of(0).expect("a member");
        let lean = Section {
            area: before.area * 0.2,
            i_y: before.i_y * 0.008,
            i_z: before.i_z * 0.2,
            ..before
        };
        let true_mass = mass_before - 0.005;
        assert!(s.set_member_section_with_mass(0, lean, Some(true_mass)));
        assert_eq!(s.section_of(0).expect("a member").area, before.area * 0.2);
        assert!((s.total_mass() - true_mass).abs() < 1e-12);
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
