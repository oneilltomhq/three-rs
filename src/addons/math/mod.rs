//! Ports of `three.js/examples/jsm/math/`: the collision pair, [`Octree`] and
//! the [`Capsule`] it can be tested against.

mod capsule;
mod octree;

pub use capsule::Capsule;
pub use octree::{Octree, OctreeCollision, OctreeRayHit, TriangleHit};
