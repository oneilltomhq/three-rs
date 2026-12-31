//! Port of `three.js/examples/jsm/math/Capsule.js`.

use crate::math::{Box3, Vector3};

/// `class Capsule` — a line segment with a radius, the collider of a walking
/// character.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    /// `Capsule.start`.
    pub start: Vector3,
    /// `Capsule.end`.
    pub end: Vector3,
    /// `Capsule.radius`.
    pub radius: f64,
}

impl Default for Capsule {
    /// `new Capsule()`: from the origin to `( 0, 1, 0 )`, radius 1.
    fn default() -> Self {
        Self::new(Vector3::ZERO, Vector3::new(0.0, 1.0, 0.0), 1.0)
    }
}

impl Capsule {
    /// `new Capsule( start, end, radius )`.
    pub fn new(start: Vector3, end: Vector3, radius: f64) -> Self {
        Self { start, end, radius }
    }

    /// `Capsule.set( start, end, radius )`.
    pub fn set(&mut self, start: &Vector3, end: &Vector3, radius: f64) -> &mut Self {
        *self = Self::new(*start, *end, radius);
        self
    }

    /// `Capsule.copy( capsule )`.
    pub fn copy(&mut self, capsule: &Self) -> &mut Self {
        *self = *capsule;
        self
    }

    /// `Capsule.getCenter( target )`.
    pub fn get_center(&self) -> Vector3 {
        let mut center = self.end;
        center.add(&self.start).multiply_scalar(0.5);
        center
    }

    /// `Capsule.translate( v )`.
    pub fn translate(&mut self, v: &Vector3) -> &mut Self {
        self.start.add(v);
        self.end.add(v);
        self
    }

    /// `Capsule.intersectsBox( box )`: conservative, one test per pair of
    /// axes.
    pub fn intersects_box(&self, box3: &Box3) -> bool {
        let (start, end, min, max) = (&self.start, &self.end, &box3.min, &box3.max);
        let radius = self.radius;
        check_aabb_axis(
            [start.x, start.y],
            [end.x, end.y],
            [min.x, max.x],
            [min.y, max.y],
            radius,
        ) && check_aabb_axis(
            [start.x, start.z],
            [end.x, end.z],
            [min.x, max.x],
            [min.z, max.z],
            radius,
        ) && check_aabb_axis(
            [start.y, start.z],
            [end.y, end.z],
            [min.y, max.y],
            [min.z, max.z],
            radius,
        )
    }
}

/// `checkAABBAxis( p1x, p1y, p2x, p2y, minx, maxx, miny, maxy, radius )`.
fn check_aabb_axis(p1: [f64; 2], p2: [f64; 2], x: [f64; 2], y: [f64; 2], radius: f64) -> bool {
    (x[0] - p1[0] < radius || x[0] - p2[0] < radius)
        && (p1[0] - x[1] < radius || p2[0] - x[1] < radius)
        && (y[0] - p1[1] < radius || y[0] - p2[1] < radius)
        && (p1[1] - y[1] < radius || p2[1] - y[1] < radius)
}
