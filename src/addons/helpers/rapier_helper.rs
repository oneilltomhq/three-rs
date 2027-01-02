//! Port of `three.js/examples/jsm/helpers/RapierHelper.js`.

use std::rc::Rc;

use super::set_segments;
use crate::core::{BufferGeometry, ObjectRef};
use crate::materials::LineBasicNodeMaterial;
use crate::math::Color;
use crate::objects::LineSegments;

/// What Rapier's `world.debugRender()` returns: line segments, two vertices
/// each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugRenderBuffers {
    /// Three floats per vertex.
    pub vertices: Vec<f32>,
    /// Four floats per vertex: linear RGB and alpha.
    pub colors: Vec<f32>,
}

/// `class RapierHelper extends LineSegments` — the outlines of a physics
/// world's colliders.
///
/// Three holds the Rapier world and calls `world.debugRender()` on it. This
/// crate does not depend on Rapier, so [`update`](Self::update) takes that
/// call's result: collect it from `rapier3d`'s `DebugRenderPipeline` through a
/// `DebugRenderBackend` that pushes each `draw_line`, or from any other
/// source of coloured lines.
pub struct RapierHelper {
    /// The `LineSegments` itself. It is empty, and draws nothing, until the
    /// first [`update`](Self::update).
    pub node: ObjectRef,
}

impl Default for RapierHelper {
    fn default() -> Self {
        Self::new()
    }
}

impl RapierHelper {
    /// `new RapierHelper( world )`.
    pub fn new() -> Self {
        // `new LineBasicMaterial( { vertexColors: true } )`.
        let mut material = LineBasicNodeMaterial::line(Color::new(1.0, 1.0, 1.0));
        material.vertex_colors = true;

        let node = LineSegments::new(Rc::new(BufferGeometry::new()), material);
        node.borrow_mut().frustum_culled = false;

        let helper = Self { node };
        helper.update(DebugRenderBuffers::default());
        helper
    }

    /// `RapierHelper.update()`: call it in the render loop, after the step.
    pub fn update(&self, buffers: DebugRenderBuffers) {
        set_segments(&self.node, buffers.vertices, Some(buffers.colors));
    }
}
