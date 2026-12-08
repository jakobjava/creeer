//! Crisp 3D white-chalk cut-line feedback under the crosshair (`solid_view.rs`, ADR-0046).

use crate::planet_aim::Target;
use crate::solid_view::SolidView;
use crate::tree_view::TreeView;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{Kind, Shape as NetShape};
use creeer_render::{Camera, DebugLines};
use creeer_server::client::Connection;
use creeer_sim::items::{ContactProfile, Edge};
use creeer_sim::solid::work::{WorkKind, WorkMaterial, WorkTool, plan_cut};
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, StemRing};
use creeer_sim::tools::Tool;
use creeer_sim::trees::spine;

const CHALK: [f32; 4] = [0.98, 0.97, 0.92, 0.96];
const GUIDE: [f32; 4] = [0.95, 0.86, 0.58, 0.82];

impl SolidView {
    /// Evaluates `plan_cut` under the crosshair and draws crisp chalk-white cut-line feedback on
    /// any workable solid, felled log, wooden block, or standing tree within reach.
    pub fn draw_cut_preview(
        &mut self,
        camera: &Camera,
        conn: &Connection,
        trees: Option<&TreeView>,
        target: Option<&Target>,
        (tools, wielding): (&[Tool], Option<u8>),
        lines: &mut DebugLines,
    ) {
        self.planned = None;
        let Some(target) = target.filter(|t| t.in_reach) else {
            return;
        };
        let Some(work_tool) = active_work_tool(conn, tools, wielding) else {
            return;
        };

        if let Some((tree_id, z)) = target.tree
            && let Some(tv) = trees
            && let Some((standing, grown)) = tv.find_standing(tree_id)
        {
            let species = &tv.forest().species[usize::from(standing.species)];
            let turn =
                spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
            let r_z = grown.radius(z).max(0.03);
            let preview_solid = self.standing_solid(tree_id).cloned().unwrap_or_else(|| {
                SolidBody::from_base(
                    SolidBase::CurvedStem {
                        rings: vec![
                            StemRing {
                                center: DVec3::new(0.0, 0.0, (z - 0.5).max(0.0)),
                                radius: r_z,
                            },
                            StemRing {
                                center: DVec3::new(0.0, 0.0, z + 0.5),
                                radius: r_z,
                            },
                        ],
                        sides: 10,
                        bark: true,
                    },
                    species.wood.clone(),
                    grown.density,
                    Some(DVec3::Z),
                )
            });
            let inv = turn.conjugate();
            let lo = inv * (camera.position - standing.base);
            let ld = (inv * camera.forward()).normalize_or(DVec3::NEG_Z);
            if let Some(hit) = preview_solid.raycast(lo, ld, 4.0) {
                let horiz = DVec3::Z.cross(hit.normal).normalize_or(DVec3::Y);
                let edge = if self.blade_turned { DVec3::Z } else { horiz };
                let aim_flat = DVec3::new(ld.x, ld.y, 0.0).normalize_or(ld);
                if let Ok(plan) = plan_cut(
                    &preview_solid,
                    WorkMaterial::wood(species.across),
                    hit,
                    aim_flat,
                    edge,
                    work_tool,
                ) {
                    self.planned = Some(plan.kind);
                    draw_plan_lines(lines, standing.base, turn, hit.normal, &plan);
                }
            }
            return;
        }

        let Some(id) = target.aimed.body else {
            return;
        };
        let Some(pose) = conn.poses().get(&id).copied() else {
            return;
        };
        let temp_solid: Option<SolidBody> = match conn.kinds.get(&id) {
            Some(Kind::Solid(_)) => self.entity_solid(id).cloned(),
            Some(Kind::Tree(tp)) => {
                let len = (tp.to - tp.from).max(0.1);
                let r = (0.5 * tp.dbh).max(0.04);
                Some(SolidBody::from_base(
                    SolidBase::CurvedStem {
                        rings: vec![
                            StemRing {
                                center: DVec3::new(0.0, 0.0, -0.5 * len),
                                radius: r,
                            },
                            StemRing {
                                center: DVec3::new(0.0, 0.0, 0.5 * len),
                                radius: r,
                            },
                        ],
                        sides: 10,
                        bark: tp.debarked < 100,
                    },
                    "wood",
                    500.0,
                    Some(DVec3::Z),
                ))
            }
            Some(Kind::Body(NetShape::Box(half), matter)) if matter.mass < 250.0 => {
                let grain = if half.x >= half.y && half.x >= half.z {
                    DVec3::X
                } else if half.y >= half.z {
                    DVec3::Y
                } else {
                    DVec3::Z
                };
                Some(SolidBody::from_base(
                    SolidBase::Box {
                        half: *half,
                        surface: FaceSurface::CutWood,
                    },
                    "wood",
                    500.0,
                    Some(grain),
                ))
            }
            _ => None,
        };
        let Some(solid) = temp_solid else {
            return;
        };
        let inv = pose.orientation.conjugate();
        let lo = inv * (camera.position - pose.position);
        let ld = (inv * camera.forward()).normalize_or(DVec3::NEG_Z);
        let Some(hit) = solid.raycast(lo, ld, 4.0) else {
            return;
        };
        let grain = solid.grain.unwrap_or(DVec3::Z);
        let perp = grain
            .cross(hit.normal)
            .normalize_or(hit.normal.any_orthonormal_vector());
        let edge = if self.blade_turned { grain } else { perp };
        let mat = if solid.grain.is_some() {
            WorkMaterial::wood(4.0e6)
        } else {
            WorkMaterial::stone(6.0e9, 180e6)
        };
        if let Ok(plan) = plan_cut(&solid, mat, hit, ld, edge, work_tool) {
            self.planned = Some(plan.kind);
            draw_plan_lines(lines, pose.position, pose.orientation, hit.normal, &plan);
        }
    }
}

/// Human-friendly verb for the active planned cut kind (shown cleanly in the crosshair prompt).
pub fn work_label(kind: WorkKind) -> &'static str {
    match kind {
        WorkKind::Notch => "Notch wood",
        WorkKind::Cleave => "Cleave along grain",
        WorkKind::Saw => "Saw kerf",
        WorkKind::Peel => "Peel bark",
        WorkKind::Bore => "Bore hole",
        WorkKind::Chip => "Chip stone",
    }
}

fn draw_plan_lines(
    lines: &mut DebugLines,
    origin: DVec3,
    turn: DQuat,
    hit_normal: DVec3,
    plan: &creeer_sim::solid::WorkPlan,
) {
    let lift = hit_normal * 0.004;
    let to_w = |p: DVec3| origin + turn * (p + lift);
    lines.line(to_w(plan.line.0), to_w(plan.line.1), CHALK);
    if let Some((ga, gb)) = plan.guide {
        lines.line(to_w(ga), to_w(gb), GUIDE);
    }
}

fn active_work_tool(conn: &Connection, tools: &[Tool], wielding: Option<u8>) -> Option<WorkTool> {
    if let Some(idx) = wielding
        && let Some(t) = tools.get(usize::from(idx))
    {
        let sw = creeer_sim::strike::swing(t);
        return Some(WorkTool {
            profile: t.contact_profile(),
            hardness: t.hardness,
            energy: sw.energy,
        });
    }
    let hands = conn.inventory.hands.as_ref()?;
    let w = hands.word.as_str();
    let is_edged =
        w.contains("axe") || w.contains("flake") || w.contains("adze") || w.contains("tool");
    is_edged.then(|| WorkTool {
        profile: ContactProfile::Wedge(Edge {
            angle: 35.0_f64.to_radians(),
            length: 0.075,
            radius: 5e-5,
        }),
        hardness: 6.0e9,
        energy: hands.swing.max(55.0),
    })
}
