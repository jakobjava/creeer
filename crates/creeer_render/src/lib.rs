//! wgpu renderer (ADR-0003).
//!
//! Everything is drawn in camera-relative space (see `creeer_math::render_space`) with a
//! reversed-Z infinite projection, so precision holds from centimetres to planetary scale.

pub mod atmosphere;
pub mod camera;
pub mod capture;
pub mod cover;
mod cover_plants;
pub mod debug_lines;
pub mod extrude;
pub mod extrude_shapes;
pub mod ground_pattern;
mod half;
pub mod heatmap;
mod material;
pub mod mesh;
pub mod parts;
pub mod primitives;
pub mod renderer;
pub mod scene;
mod shadow;
#[cfg(test)]
mod shadow_filter;
pub mod skin;
pub mod stones;
pub mod terrain;
pub mod tree_foliage;
pub mod tree_mesh;
pub mod twisted;
pub mod vertex;
pub mod vessel;

pub use atmosphere::{Atmosphere, SeaSurface, Sky};
pub use camera::Camera;
pub use capture::Image;
pub use debug_lines::{Color, DebugLines, LineVertex};
pub use heatmap::{Heatmap, Palette};
pub use mesh::{MeshArena, MeshData, MeshId, MeshVertex};
pub use renderer::{Frame, GpuTime, OverlayFrame, RenderError, RenderStats, Renderer};
pub use scene::{
    Character, Instance, Lighting, Material, Preview, SURROUNDINGS, Scene, srgb_to_linear,
};
pub use shadow::ShadowQuality;
pub use terrain::{GroundLayer, TerrainFrame, TerrainMeshData, TerrainVertex};
pub use vertex::Grain;
/// Re-exported so the client does not need its own (possibly mismatched) wgpu dependency.
pub use wgpu;
