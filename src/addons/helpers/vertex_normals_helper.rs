//! Port of `three.js/examples/jsm/helpers/VertexNormalsHelper.js`.

use std::rc::Rc;

use crate::core::{BufferAttribute, BufferGeometry, ObjectRef};
use crate::materials::LineBasicNodeMaterial;
use crate::math::{Color, Matrix3, Matrix4, Vector3};
use crate::objects::LineSegments;

/// `class VertexNormalsHelper extends LineSegments` — a line from each vertex
/// of `object` along its normal, in world space: add it to the scene, not to
/// the object, and call [`update`](Self::update) when the object moves.
pub struct VertexNormalsHelper {
    /// The `LineSegments` itself.
    pub node: ObjectRef,
    /// `VertexNormalsHelper.object`.
    pub object: ObjectRef,
    /// `VertexNormalsHelper.size` — the lines' length.
    pub size: f64,
}

impl VertexNormalsHelper {
    /// `new VertexNormalsHelper( object, size, color )`. Three's defaults are
    /// 1 and `0xff0000`.
    ///
    /// # Panics
    ///
    /// If `object` has no geometry with a `normal` attribute, where three
    /// throws.
    pub fn new(object: &ObjectRef, size: f64, color: Color) -> Self {
        let helper = Self {
            node: vertex_lines(object, "normal", color, "VertexNormalsHelper"),
            object: object.clone(),
            size,
        };
        helper.update();
        helper
    }

    /// `VertexNormalsHelper.update()`.
    pub fn update(&self) {
        update_vertex_lines(&self.node, &self.object, "normal", |matrix_world| {
            let mut normal_matrix = Matrix3::identity();
            normal_matrix.get_normal_matrix(matrix_world);
            move |normal| {
                normal
                    .apply_matrix3(&normal_matrix)
                    .normalize()
                    .multiply_scalar(self.size);
            }
        });
    }
}

fn geometry_of(object: &ObjectRef) -> Rc<BufferGeometry> {
    object
        .borrow()
        .geometry()
        .expect("three-rs: a vertex helper's object has a geometry")
        .clone()
}

fn attribute_of<'a>(geometry: &'a BufferGeometry, name: &str) -> &'a BufferAttribute {
    geometry.get_attribute(name).unwrap_or_else(|| {
        panic!("three-rs: a vertex helper's object has no \"{name}\" attribute to show")
    })
}

/// The constructor this helper and `VertexTangentsHelper` have in common: a
/// segment for each item of the object's attribute `name`.
pub(super) fn vertex_lines(
    object: &ObjectRef,
    name: &str,
    color: Color,
    object_type: &'static str,
) -> ObjectRef {
    let count = attribute_of(&geometry_of(object), name).count();
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", BufferAttribute::new(vec![0.0; count * 6], 3));

    let node = LineSegments::new(Rc::new(geometry), LineBasicNodeMaterial::line(color));
    {
        let mut helper = node.borrow_mut();
        helper.object_type = object_type;
        // The object's world transformation is in the vertices.
        helper.matrix_auto_update = false;
    }
    node
}

/// The two helpers' `update()`. `to_world` is given the object's world matrix
/// and returns what turns an item of the attribute into the segment's vector.
pub(super) fn update_vertex_lines<F: Fn(&mut Vector3)>(
    node: &ObjectRef,
    object: &ObjectRef,
    name: &str,
    to_world: impl FnOnce(&Matrix4) -> F,
) {
    object.update_matrix_world(true);
    let matrix_world = object.borrow().matrix_world;
    let to_world = to_world(&matrix_world);

    let source = geometry_of(object);
    let vectors = attribute_of(&source, name);
    let origins = attribute_of(&source, "position");

    let geometry = geometry_of(node);
    let position = attribute_of(&geometry, "position");
    {
        // for simplicity, ignore index and drawcalls, and render every vector
        let mut array = position.array_mut();
        let (segments, _) = array.as_chunks_mut::<6>();
        let count = origins.count().min(vectors.count());
        for (i, segment) in segments.iter_mut().enumerate().take(count) {
            let mut start = origins.get_vector3(i);
            start.apply_matrix4(&matrix_world);

            let mut end = vectors.get_vector3(i);
            to_world(&mut end);
            end.add(&start);

            *segment = [start.x, start.y, start.z, end.x, end.y, end.z].map(|v| v as f32);
        }
    }
    position.set_needs_update();
}
