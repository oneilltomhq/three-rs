//! Port of `three.js/examples/jsm/helpers/VertexTangentsHelper.js`.

use super::vertex_normals_helper::{update_vertex_lines, vertex_lines};
use crate::core::ObjectRef;
use crate::math::Color;

/// `class VertexTangentsHelper extends LineSegments` — a line from each vertex
/// of `object` along its tangent, in world space: add it to the scene, not to
/// the object, and call [`update`](Self::update) when the object moves.
///
/// The tangents are the geometry's `tangent` attribute, as a glTF file can
/// bring it; `BufferGeometry.computeTangents()` is not ported.
pub struct VertexTangentsHelper {
    /// The `LineSegments` itself.
    pub node: ObjectRef,
    /// `VertexTangentsHelper.object`.
    pub object: ObjectRef,
    /// `VertexTangentsHelper.size` — the lines' length.
    pub size: f64,
}

impl VertexTangentsHelper {
    /// `new VertexTangentsHelper( object, size, color )`. Three's defaults are
    /// 1 and `0x00ffff`.
    ///
    /// # Panics
    ///
    /// If `object` has no geometry with a `tangent` attribute, where three
    /// throws.
    pub fn new(object: &ObjectRef, size: f64, color: Color) -> Self {
        let helper = Self {
            node: vertex_lines(object, "tangent", color, "VertexTangentsHelper"),
            object: object.clone(),
            size,
        };
        helper.update();
        helper
    }

    /// `VertexTangentsHelper.update()`.
    pub fn update(&self) {
        update_vertex_lines(&self.node, &self.object, "tangent", |matrix_world| {
            let matrix_world = *matrix_world;
            move |tangent| {
                tangent
                    .transform_direction(&matrix_world)
                    .multiply_scalar(self.size);
            }
        });
    }
}
