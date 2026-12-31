//! Port of `three.js/examples/jsm/math/Octree.js`.

use std::rc::Rc;

use super::Capsule;
use crate::core::{Layers, ObjectRef};
use crate::math::{Box3, Line3, Ray, Sphere, Triangle, Vector3};

const EPS: f64 = 1e-10;

/// What a shape's test against one triangle returns: three's
/// `{ normal, point, depth }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriangleHit {
    /// The direction that separates the shape from the triangle.
    pub normal: Vector3,
    /// The contact point.
    pub point: Vector3,
    /// How far the shape is in, along `normal`.
    pub depth: f64,
}

/// What a shape's test against the whole tree returns: three's
/// `{ normal, depth }`. Moving the shape by `normal * depth` takes it out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OctreeCollision {
    /// The direction to move the shape in.
    pub normal: Vector3,
    /// How far to move it.
    pub depth: f64,
}

/// What [`Octree::ray_intersect`] returns: three's
/// `{ distance, triangle, position }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OctreeRayHit {
    /// The distance from the ray's origin.
    pub distance: f64,
    /// The triangle that was hit.
    pub triangle: Triangle,
    /// The point that was hit.
    pub position: Vector3,
}

/// `class Octree` — triangles sorted into recursively halved boxes, to test
/// a ray, sphere, capsule or box against a world without visiting all of it.
///
/// ```no_run
/// # use three_rs::addons::math::{Capsule, Octree};
/// # let scene = three_rs::core::Object3D::new_node();
/// let mut octree = Octree::new();
/// octree.from_graph_node(&scene);
/// let collision = octree.capsule_intersect(&Capsule::default());
/// ```
///
/// Where three returns `false` for no intersection, this returns `None`, and
/// the `get*Triangles( shape, triangles )` methods push the triangles a leaf
/// shares with its neighbours once, by identity, as three's `indexOf()` does.
#[derive(Clone, Debug)]
pub struct Octree {
    /// `Octree.box`: `None` before [`build`](Self::build) and after
    /// [`clear`](Self::clear).
    pub box3: Option<Box3>,
    /// `Octree.bounds` — the triangles' bounds, without `box`'s margin.
    pub bounds: Box3,
    /// `Octree.layers` — the meshes [`from_graph_node`](Self::from_graph_node)
    /// takes.
    pub layers: Layers,
    /// `Octree.trianglesPerLeaf`, 8 by default: a box with more is split.
    pub triangles_per_leaf: usize,
    /// `Octree.maxLevel`, 16 by default: how deep the splits go.
    pub max_level: usize,
    sub_trees: Vec<Octree>,
    triangles: Vec<Rc<Triangle>>,
}

impl Default for Octree {
    /// `new Octree()`.
    fn default() -> Self {
        Self {
            box3: None,
            bounds: Box3::default(),
            layers: Layers::default(),
            triangles_per_leaf: 8,
            max_level: 16,
            sub_trees: Vec::new(),
            triangles: Vec::new(),
        }
    }
}

impl Octree {
    /// `new Octree()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `new Octree( box )`.
    pub fn with_box(box3: Box3) -> Self {
        Self {
            box3: Some(box3),
            ..Self::default()
        }
    }

    /// `Octree.subTrees` — the octants that hold any triangles.
    pub fn sub_trees(&self) -> &[Octree] {
        &self.sub_trees
    }

    /// `Octree.triangles` — a leaf's triangles; empty on a box that was split.
    pub fn triangles(&self) -> &[Rc<Triangle>] {
        &self.triangles
    }

    /// `Octree.addTriangle( triangle )`. [`build`](Self::build) sorts it in.
    pub fn add_triangle(&mut self, triangle: Triangle) -> &mut Self {
        self.bounds
            .expand_by_point(&triangle.a)
            .expand_by_point(&triangle.b)
            .expand_by_point(&triangle.c);
        self.triangles.push(Rc::new(triangle));
        self
    }

    /// `Octree.calcBox()`.
    pub fn calc_box(&mut self) -> &mut Self {
        let mut box3 = self.bounds;
        // offset small amount to account for regular grid
        box3.min.sub_scalar(0.01);
        self.box3 = Some(box3);
        self
    }

    /// `Octree.split( level )`.
    pub fn split(&mut self, level: usize) -> &mut Self {
        let Some(box3) = self.box3 else {
            return self;
        };

        let mut halfsize = box3.max;
        halfsize.sub(&box3.min).multiply_scalar(0.5);

        let mut sub_trees = Vec::with_capacity(8);
        for x in [0.0, 1.0] {
            for y in [0.0, 1.0] {
                for z in [0.0, 1.0] {
                    let mut min = Vector3::new(x, y, z);
                    min.multiply(&halfsize).add(&box3.min);
                    let mut max = min;
                    max.add(&halfsize);

                    let mut sub_tree = Self::with_box(Box3::new(min, max));
                    sub_tree.triangles_per_leaf = self.triangles_per_leaf;
                    sub_tree.max_level = self.max_level;
                    sub_trees.push(sub_tree);
                }
            }
        }

        while let Some(triangle) = self.triangles.pop() {
            for sub_tree in &mut sub_trees {
                let bounds = sub_tree.box3.as_ref();
                if bounds.is_some_and(|box3| box3.intersects_triangle(&triangle)) {
                    sub_tree.triangles.push(Rc::clone(&triangle));
                }
            }
        }

        for mut sub_tree in sub_trees {
            let len = sub_tree.triangles.len();
            if len > self.triangles_per_leaf && level < self.max_level {
                sub_tree.split(level + 1);
            }
            if len != 0 {
                self.sub_trees.push(sub_tree);
            }
        }

        self
    }

    /// `Octree.build()`.
    pub fn build(&mut self) -> &mut Self {
        self.calc_box();
        self.split(0)
    }

    /// The four `get*Triangles()` methods, which differ in the box test alone.
    fn collect(&self, hits: &dyn Fn(&Box3) -> bool, triangles: &mut Vec<Rc<Triangle>>) {
        for sub_tree in &self.sub_trees {
            if !sub_tree.box3.as_ref().is_some_and(hits) {
                continue;
            }
            if sub_tree.triangles.is_empty() {
                sub_tree.collect(hits, triangles);
                continue;
            }
            for triangle in &sub_tree.triangles {
                if !triangles.iter().any(|known| Rc::ptr_eq(known, triangle)) {
                    triangles.push(Rc::clone(triangle));
                }
            }
        }
    }

    /// `Octree.getRayTriangles( ray, triangles )`.
    pub fn get_ray_triangles(&self, ray: &Ray, triangles: &mut Vec<Rc<Triangle>>) {
        self.collect(&|box3| ray.intersects_box(box3), triangles);
    }

    /// `Octree.getSphereTriangles( sphere, triangles )`.
    pub fn get_sphere_triangles(&self, sphere: &Sphere, triangles: &mut Vec<Rc<Triangle>>) {
        self.collect(&|box3| sphere.intersects_box(box3), triangles);
    }

    /// `Octree.getBoxTriangles( box, triangles )`.
    pub fn get_box_triangles(&self, box3: &Box3, triangles: &mut Vec<Rc<Triangle>>) {
        self.collect(&|other| box3.intersects_box(other), triangles);
    }

    /// `Octree.getCapsuleTriangles( capsule, triangles )`.
    pub fn get_capsule_triangles(&self, capsule: &Capsule, triangles: &mut Vec<Rc<Triangle>>) {
        self.collect(&|box3| capsule.intersects_box(box3), triangles);
    }

    /// `Octree.triangleCapsuleIntersect( capsule, triangle )`.
    pub fn triangle_capsule_intersect(
        &self,
        capsule: &Capsule,
        triangle: &Triangle,
    ) -> Option<TriangleHit> {
        let plane = triangle.get_plane();

        let d1 = plane.distance_to_point(&capsule.start) - capsule.radius;
        let d2 = plane.distance_to_point(&capsule.end) - capsule.radius;
        if (d1 > 0.0 && d2 > 0.0) || (d1 < -capsule.radius && d2 < -capsule.radius) {
            return None;
        }

        let delta = (d1 / (d1.abs() + d2.abs())).abs();
        let mut intersect_point = capsule.start;
        intersect_point.lerp(&capsule.end, delta);
        if triangle.contains_point(&intersect_point) {
            return Some(TriangleHit {
                normal: plane.normal,
                point: intersect_point,
                depth: d1.min(d2).abs(),
            });
        }

        let line1 = Line3::new(capsule.start, capsule.end);
        for line2 in edges(triangle) {
            let (point1, point2) = line_to_line_closest_points(&line1, &line2);
            if point1.distance_to_squared(&point2) < capsule.radius * capsule.radius {
                return Some(TriangleHit {
                    normal: direction(&point2, &point1),
                    point: point2,
                    depth: capsule.radius - point1.distance_to(&point2),
                });
            }
        }

        None
    }

    /// `Octree.triangleBoxIntersect( box, triangle )`.
    pub fn triangle_box_intersect(&self, box3: &Box3, triangle: &Triangle) -> Option<TriangleHit> {
        // Three's cheap check is this one, axis by axis.
        let mut bounds = Box3::default();
        bounds.set_from_points(&[triangle.a, triangle.b, triangle.c]);
        if !box3.intersects_box(&bounds) || !box3.intersects_triangle(triangle) {
            return None;
        }

        // there is an intersection, now compute collision data

        let plane = triangle.get_plane();

        // determine which corner of the box is "deepest" into the plane
        let corner = |normal: f64, min: f64, max: f64| if normal > 0.0 { min } else { max };
        let mut point = Vector3::new(
            corner(plane.normal.x, box3.min.x, box3.max.x),
            corner(plane.normal.y, box3.min.y, box3.max.y),
            corner(plane.normal.z, box3.min.z, box3.max.z),
        );

        // the distance from the plane to that corner is negative because of
        // the intersection
        let distance = plane.distance_to_point(&point);

        // project the point onto the triangle surface
        point.add_scaled_vector(&plane.normal, -distance);

        Some(TriangleHit {
            normal: plane.normal,
            point,
            depth: -distance,
        })
    }

    /// `Octree.triangleSphereIntersect( sphere, triangle )`.
    pub fn triangle_sphere_intersect(
        &self,
        sphere: &Sphere,
        triangle: &Triangle,
    ) -> Option<TriangleHit> {
        let plane = triangle.get_plane();
        if !sphere.intersects_plane(&plane) {
            return None;
        }

        let plain_point = plane.project_point(&sphere.center);
        if triangle.contains_point(&sphere.center) {
            return Some(TriangleHit {
                normal: plane.normal,
                point: plain_point,
                depth: plane.distance_to_sphere(sphere).abs(),
            });
        }

        for line in edges(triangle) {
            let point = line.closest_point_to_point(&plain_point, true);
            let d = point.distance_to_squared(&sphere.center);
            if d < sphere.radius * sphere.radius {
                return Some(TriangleHit {
                    normal: direction(&point, &sphere.center),
                    point,
                    depth: sphere.radius - d.sqrt(),
                });
            }
        }

        None
    }

    /// `Octree.boxIntersect( box )`.
    pub fn box_intersect(&self, box3: &Box3) -> Option<OctreeCollision> {
        let mut triangles = Vec::new();
        self.get_box_triangles(box3, &mut triangles);

        let mut moved = *box3;
        let mut hit = false;
        for triangle in &triangles {
            if let Some(result) = self.triangle_box_intersect(&moved, triangle) {
                hit = true;
                moved.translate(&push(&result));
            }
        }
        hit.then(|| collision(&box3.get_center(), &moved.get_center()))
    }

    /// `Octree.sphereIntersect( sphere )`.
    pub fn sphere_intersect(&self, sphere: &Sphere) -> Option<OctreeCollision> {
        let mut triangles = Vec::new();
        self.get_sphere_triangles(sphere, &mut triangles);

        let mut moved = *sphere;
        let mut hit = false;
        for triangle in &triangles {
            if let Some(result) = self.triangle_sphere_intersect(&moved, triangle) {
                hit = true;
                moved.center.add(&push(&result));
            }
        }
        hit.then(|| collision(&sphere.center, &moved.center))
    }

    /// `Octree.capsuleIntersect( capsule )`.
    pub fn capsule_intersect(&self, capsule: &Capsule) -> Option<OctreeCollision> {
        let mut triangles = Vec::new();
        self.get_capsule_triangles(capsule, &mut triangles);

        let mut moved = *capsule;
        let mut hit = false;
        for triangle in &triangles {
            if let Some(result) = self.triangle_capsule_intersect(&moved, triangle) {
                hit = true;
                moved.translate(&push(&result));
            }
        }
        hit.then(|| collision(&capsule.get_center(), &moved.get_center()))
    }

    /// `Octree.rayIntersect( ray )`: the nearest front face the ray meets.
    pub fn ray_intersect(&self, ray: &Ray) -> Option<OctreeRayHit> {
        let mut triangles = Vec::new();
        self.get_ray_triangles(ray, &mut triangles);

        let mut nearest: Option<OctreeRayHit> = None;
        for triangle in &triangles {
            let Some(position) =
                ray.intersect_triangle(&triangle.a, &triangle.b, &triangle.c, true)
            else {
                continue;
            };
            let distance = position.distance_to(&ray.origin);
            if nearest.is_none_or(|hit| distance < hit.distance) {
                nearest = Some(OctreeRayHit {
                    distance,
                    triangle: **triangle,
                    position,
                });
            }
        }
        nearest
    }

    /// `Octree.fromGraphNode( group )`: adds the triangles of every mesh
    /// under `group` (itself included) that is on one of
    /// [`layers`](Self::layers), in world space, and builds the tree.
    ///
    /// # Panics
    ///
    /// If a mesh's geometry has no `position`, where three throws.
    #[allow(clippy::wrong_self_convention)] // three's name for a method that fills `this`
    pub fn from_graph_node(&mut self, group: &ObjectRef) -> &mut Self {
        group.update_world_matrix(true, true);

        group.traverse(&mut |node| {
            let object = node.borrow();
            if !object.is_mesh() || !self.layers.test(&object.layers) {
                return;
            }
            let Some(geometry) = object.geometry() else {
                return;
            };
            let position = geometry
                .position()
                .expect("three-rs: an Octree's mesh has a position attribute");
            let vertex = |i: usize| {
                let i = geometry.index.as_ref().map_or(i, |index| index.get_x(i));
                let mut v = position.get_vector3(i);
                v.apply_matrix4(&object.matrix_world);
                v
            };
            let count = geometry
                .index
                .as_ref()
                .map_or_else(|| position.count(), |index| index.count());
            for i in 0..count / 3 {
                self.add_triangle(Triangle::new(
                    vertex(i * 3),
                    vertex(i * 3 + 1),
                    vertex(i * 3 + 2),
                ));
            }
        });

        self.build()
    }

    /// `Octree.clear()`.
    pub fn clear(&mut self) -> &mut Self {
        self.box3 = None;
        self.bounds.make_empty();
        self.sub_trees.clear();
        self.triangles.clear();
        self
    }
}

fn edges(triangle: &Triangle) -> [Line3; 3] {
    [
        Line3::new(triangle.a, triangle.b),
        Line3::new(triangle.b, triangle.c),
        Line3::new(triangle.c, triangle.a),
    ]
}

/// The unit vector from `from` to `to`.
fn direction(from: &Vector3, to: &Vector3) -> Vector3 {
    let mut v = *to;
    v.sub(from);
    v.normalized()
}

/// The move that takes a shape out of the triangle it hit.
fn push(hit: &TriangleHit) -> Vector3 {
    let mut v = hit.normal;
    v.multiply_scalar(hit.depth);
    v
}

fn collision(before: &Vector3, after: &Vector3) -> OctreeCollision {
    let mut normal = *after;
    normal.sub(before);
    let depth = normal.length();
    normal.normalize();
    OctreeCollision { normal, depth }
}

/// The module's `lineToLineClosestPoints( line1, line2, target1, target2 )`,
/// returning both targets.
fn line_to_line_closest_points(line1: &Line3, line2: &Line3) -> (Vector3, Vector3) {
    let r = line1.delta();
    let s = line2.delta();
    let mut w = line2.start;
    w.sub(&line1.start);

    let a = r.dot(&s);
    let b = r.dot(&r);
    let c = s.dot(&s);
    let d = s.dot(&w);
    let e = r.dot(&w);

    let divisor = b * c - a * a;
    let t1 = if divisor.abs() < EPS {
        let d1 = -d / c;
        let d2 = (a - d) / c;
        if (d1 - 0.5).abs() < (d2 - 0.5).abs() {
            0.0
        } else {
            1.0
        }
    } else {
        (e * c - d * a) / divisor
    };

    // clamp to the segments. if the closest point on the second segment has
    // to be clamped, the one on the first segment must be recomputed

    let mut t1 = t1.clamp(0.0, 1.0);
    let mut t2 = (t1 * a - d) / c;
    if !(0.0..=1.0).contains(&t2) {
        t2 = t2.clamp(0.0, 1.0);
        if b > EPS {
            t1 = ((t2 * a + e) / b).clamp(0.0, 1.0);
        }
    }

    let at = |direction: Vector3, t: f64, start: &Vector3| {
        let mut point = direction;
        point.multiply_scalar(t).add(start);
        point
    };
    (at(r, t1, &line1.start), at(s, t2, &line2.start))
}
