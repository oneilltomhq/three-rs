//! Port of `three.js/examples/jsm/helpers/OctreeHelper.js`.

use std::rc::Rc;

use super::set_segments;
use crate::addons::math::Octree;
use crate::core::{BufferGeometry, ObjectRef};
use crate::materials::LineBasicNodeMaterial;
use crate::math::Color;
use crate::objects::LineSegments;

/// `class OctreeHelper extends LineSegments` — the edges of every box of an
/// [`Octree`], at every level but the root's.
///
/// Three keeps the octree in a field for `update()` to read. Here the
/// application owns it, so [`update`](Self::update) takes it again.
pub struct OctreeHelper {
    /// The `LineSegments` itself.
    pub node: ObjectRef,
}

impl OctreeHelper {
    /// `new OctreeHelper( octree, color )`. Three's default colour is
    /// `0xffff00`.
    pub fn new(octree: &Octree, color: Color) -> Self {
        let node = LineSegments::new(
            Rc::new(BufferGeometry::new()),
            LineBasicNodeMaterial::line(color),
        );
        node.borrow_mut().object_type = "OctreeHelper";

        let helper = Self { node };
        helper.update(octree);
        helper
    }

    /// `OctreeHelper.update()`: call it when the octree's structure changes.
    pub fn update(&self, octree: &Octree) {
        let mut vertices = Vec::new();
        traverse(octree.sub_trees(), &mut vertices);
        set_segments(&self.node, vertices, None);
    }
}

fn traverse(tree: &[Octree], vertices: &mut Vec<f32>) {
    // The corners, numbered as in `BoxHelper`.
    const EDGES: [usize; 24] = [
        0, 1, 1, 2, 2, 3, 3, 0, 4, 5, 5, 6, 6, 7, 7, 4, 0, 4, 1, 5, 2, 6, 3, 7,
    ];

    for sub_tree in tree {
        if let Some(box3) = sub_tree.box3 {
            let (min, max) = (box3.min, box3.max);
            let corners = [
                [max.x, max.y, max.z],
                [min.x, max.y, max.z],
                [min.x, min.y, max.z],
                [max.x, min.y, max.z],
                [max.x, max.y, min.z],
                [min.x, max.y, min.z],
                [min.x, min.y, min.z],
                [max.x, min.y, min.z],
            ];
            vertices.extend(EDGES.iter().flat_map(|&i| corners[i].map(|v| v as f32)));
        }

        traverse(sub_tree.sub_trees(), vertices);
    }
}
