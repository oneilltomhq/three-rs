//! Port of `test/unit/addons/math/Octree.tests.js`. `tests/helpers_core.rs`
//! compares the boxes and every intersection test with three's own class.

use std::rc::Rc;

use three_rs::addons::math::{Capsule, Octree};
use three_rs::core::ObjectRef;
use three_rs::geometries::sphere_geometry;
use three_rs::materials::MeshBasicNodeMaterial;
use three_rs::math::{Ray, Vector3};
use three_rs::objects::Mesh;

fn sphere() -> ObjectRef {
    Mesh::new(
        Rc::new(sphere_geometry(2.0, 12, 8)),
        MeshBasicNodeMaterial::new(),
    )
}

fn depth(octree: &Octree) -> usize {
    let below = octree.sub_trees().iter().map(|tree| 1 + depth(tree));
    below.max().unwrap_or(0)
}

fn check_surface(octree: &Octree) {
    let ray = Ray::new(Vector3::new(0.0, 0.0, 5.0), Vector3::new(0.0, 0.0, -1.0));
    let result = octree
        .ray_intersect(&ray)
        .expect("The tree still finds the sphere surface");
    assert!(
        (result.distance - 3.0).abs() < 1e-8,
        "The intersection distance is unchanged"
    );
}

#[test]
fn max_level_applies_to_recursive_splits() {
    let mut octree = Octree::new();
    octree.max_level = 1;
    octree.from_graph_node(&sphere());
    assert_eq!(depth(&octree), 2);
    check_surface(&octree);
}

#[test]
fn triangles_per_leaf_applies_to_recursive_splits() {
    let mut octree = Octree::new();
    octree.triangles_per_leaf = 32;
    octree.from_graph_node(&sphere());
    assert_eq!(depth(&octree), 2);
    check_surface(&octree);
}

/// Not in three's suite: an octree that was never built, or was cleared, is
/// empty and hits nothing.
#[test]
fn an_empty_octree_hits_nothing() {
    let mut octree = Octree::new();
    assert_eq!(octree.capsule_intersect(&Capsule::default()), None);
    octree.from_graph_node(&sphere());
    octree.clear();
    assert!(octree.box3.is_none() && octree.bounds.is_empty());
    assert_eq!(octree.capsule_intersect(&Capsule::default()), None);
}
