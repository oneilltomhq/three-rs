//! `SVGLoader.pointsToStroke()` and `pointsToStrokeWithBuffers()`.

use super::{StrokeLineCap, StrokeLineJoin, SvgLoader, SvgStyle};
use crate::core::{BufferAttribute, BufferGeometry};
use crate::extras::shape_utils;
use crate::math::Vector2;

/// The `vertices`, `normals` and `uvs` arrays of
/// [`SvgLoader::points_to_stroke_with_buffers`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StrokeBuffers {
    /// Three values per vertex.
    pub vertices: Vec<f64>,
    /// Three values per vertex.
    pub normals: Vec<f64>,
    /// Two values per vertex: `u` along the path, `v` across it.
    pub uvs: Vec<f64>,
}

fn set(array: &mut Vec<f64>, at: usize, values: &[f64]) {
    if array.len() < at + values.len() {
        array.resize(at + values.len(), 0.0);
    }
    array[at..at + values.len()].copy_from_slice(values);
}

fn add(a: Vector2, b: Vector2) -> Vector2 {
    Vector2::new(a.x + b.x, a.y + b.y)
}

fn sub(a: Vector2, b: Vector2) -> Vector2 {
    Vector2::new(a.x - b.x, a.y - b.y)
}

fn scale(mut a: Vector2, s: f64) -> Vector2 {
    *a.multiply_scalar(s)
}

fn normalize(mut a: Vector2) -> Vector2 {
    *a.normalize()
}

fn get_normal(p1: Vector2, p2: Vector2) -> Vector2 {
    let along = sub(p2, p1);
    normalize(Vector2::new(-along.y, along.x))
}

/// Creates a new array if necessary with duplicated points removed. This does
/// not remove duplicated initial and ending points of a closed path.
fn remove_duplicated_points(points: &[Vector2], min_distance: f64) -> Vec<Vector2> {
    let Some(last) = points.len().checked_sub(1) else {
        return Vec::new();
    };
    let duplicated = |i: usize| points[i].distance_to(&points[i + 1]) < min_distance;
    if !(1..last).any(duplicated) {
        return points.to_vec();
    }
    let mut kept = vec![points[0]];
    kept.extend((1..last).filter(|&i| !duplicated(i)).map(|i| points[i]));
    kept.push(points[last]);
    kept
}

/// The left and the right side of the stroke at a point.
#[derive(Clone, Copy, Default)]
struct Sides {
    l: Vector2,
    r: Vector2,
}

impl Sides {
    fn new(point: Vector2, offset: Vector2) -> Self {
        Self {
            l: sub(point, offset),
            r: add(point, offset),
        }
    }
}

/// The variables of the algorithm that its functions share.
struct Stroke<'a> {
    buffers: Option<&'a mut StrokeBuffers>,
    /// In vertices.
    at: usize,
    num_vertices: usize,
    arc_divisions: usize,
    last: Sides,
    current: Sides,
    next: Sides,
    current_point: Vector2,
    inner: Vector2,
    outer: Vector2,
    u0: f64,
    u1: f64,
}

impl Stroke<'_> {
    fn add_vertex(&mut self, position: Vector2, u: f64, v: f64) {
        if let Some(buffers) = &mut self.buffers {
            let at = self.at;
            set(
                &mut buffers.vertices,
                at * 3,
                &[position.x, position.y, 0.0],
            );
            set(&mut buffers.normals, at * 3, &[0.0, 0.0, 1.0]);
            set(&mut buffers.uvs, at * 2, &[u, v]);
            self.at += 1;
        }
        self.num_vertices += 3;
    }

    fn triangle(&mut self, vertices: [(Vector2, f64, f64); 3]) {
        for (position, u, v) in vertices {
            self.add_vertex(position, u, v);
        }
    }

    /// `p1` and `p2` are points of the arc, in clockwise direction.
    fn make_circular_sector(&mut self, center: Vector2, p1: Vector2, p2: Vector2, u: f64, v: f64) {
        let mut angle = std::f64::consts::PI;
        let dot = normalize(sub(p1, center)).dot(&normalize(sub(p2, center)));
        if dot.abs() < 1.0 {
            angle = dot.acos().abs();
        }
        angle /= self.arc_divisions as f64;

        let mut from = p1;
        for _ in 1..self.arc_divisions {
            let mut to = from;
            to.rotate_around(&center, angle);
            self.triangle([(from, u, v), (to, u, v), (center, u, 0.5)]);
            from = to;
        }
        self.triangle([(from, u, v), (p2, u, v), (center, u, 0.5)]);
    }

    fn make_segment_triangles(&mut self) {
        let (last, current, u0, u1) = (self.last, self.current, self.u0, self.u1);
        self.triangle([(last.r, u0, 1.0), (last.l, u0, 0.0), (current.l, u1, 0.0)]);
        self.triangle([
            (last.r, u0, 1.0),
            (current.l, u1, 0.0),
            (current.r, u1, 1.0),
        ]);
    }

    /// The segment, with its inner side cut at the inner point. `outer` is
    /// the end of its other side.
    fn make_segment_to_inner_point(&mut self, is_left: bool, outer: Vector2) {
        let (last, inner, u0, u1) = (self.last, self.inner, self.u0, self.u1);
        if is_left {
            self.triangle([(last.r, u0, 1.0), (last.l, u0, 0.0), (outer, u1, 0.0)]);
            self.triangle([(last.r, u0, 1.0), (outer, u1, 0.0), (inner, u1, 1.0)]);
        } else {
            self.triangle([(last.r, u0, 1.0), (last.l, u0, 0.0), (outer, u1, 1.0)]);
            self.triangle([(last.l, u0, 0.0), (inner, u1, 0.0), (outer, u1, 1.0)]);
        }
    }

    fn make_segment_with_bevel_join(&mut self, is_left: bool, inner_side_modified: bool) {
        let (current, next, u) = (self.current, self.next, self.u1);
        if inner_side_modified {
            // Optimized segment + bevel triangles
            let inner = self.inner;
            self.make_segment_to_inner_point(is_left, if is_left { current.l } else { current.r });
            if is_left {
                self.triangle([(current.l, u, 0.0), (next.l, u, 0.0), (inner, u, 0.5)]);
            } else {
                self.triangle([(current.r, u, 1.0), (inner, u, 0.0), (next.r, u, 1.0)]);
            }
        } else {
            // Bevel join triangle. The segment triangles are done in the main loop
            let point = self.current_point;
            if is_left {
                self.triangle([(current.l, u, 0.0), (next.l, u, 0.0), (point, u, 0.5)]);
            } else {
                self.triangle([(current.r, u, 1.0), (point, u, 0.5), (next.r, u, 1.0)]);
            }
        }
    }

    fn create_segment_triangles_with_middle_section(
        &mut self,
        is_left: bool,
        inner_side_modified: bool,
    ) {
        if !inner_side_modified {
            return;
        }
        let (current, next, inner) = (self.current, self.next, self.inner);
        let (point, u0, u1) = (self.current_point, self.u0, self.u1);
        self.make_segment_to_inner_point(is_left, if is_left { current.l } else { current.r });
        if is_left {
            self.triangle([(current.l, u0, 0.0), (point, u1, 0.5), (inner, u1, 1.0)]);
            self.triangle([(point, u1, 0.5), (next.l, u0, 0.0), (inner, u1, 1.0)]);
        } else {
            self.triangle([(current.r, u0, 1.0), (inner, u1, 0.0), (point, u1, 0.5)]);
            self.triangle([(point, u1, 0.5), (inner, u1, 0.0), (next.r, u0, 1.0)]);
        }
    }

    /// The join of a miter that is cut at the miter limit.
    fn make_miter_clip_join(&mut self, is_left: bool, miter_fraction: f64) {
        let (current, next, outer) = (self.current, self.next, self.outer);
        let (point, u) = (self.current_point, self.u1);
        let clip = |from: Vector2| add(scale(sub(outer, from), miter_fraction), from);
        if is_left {
            let (a, b) = (clip(current.l), clip(next.l));
            self.triangle([(current.l, u, 0.0), (a, u, 0.0), (point, u, 0.5)]);
            self.triangle([(point, u, 0.5), (a, u, 0.0), (b, u, 0.0)]);
            self.triangle([(point, u, 0.5), (b, u, 0.0), (next.l, u, 0.0)]);
        } else {
            let (a, b) = (clip(current.r), clip(next.r));
            self.triangle([(current.r, u, 1.0), (point, u, 0.5), (a, u, 1.0)]);
            self.triangle([(point, u, 0.5), (b, u, 1.0), (a, u, 1.0)]);
            self.triangle([(point, u, 0.5), (next.r, u, 1.0), (b, u, 1.0)]);
        }
    }

    fn make_miter_join(&mut self, is_left: bool, inner_side_modified: bool) {
        let (current, next, outer) = (self.current, self.next, self.outer);
        let (point, u) = (self.current_point, self.u1);
        if inner_side_modified {
            // Optimized segment + join triangles
            self.make_segment_to_inner_point(is_left, outer);
            if is_left {
                self.next.l = outer;
            } else {
                self.next.r = outer;
            }
        } else if is_left {
            // Add extra miter join triangles
            self.triangle([(current.l, u, 0.0), (outer, u, 0.0), (point, u, 0.5)]);
            self.triangle([(point, u, 0.5), (outer, u, 0.0), (next.l, u, 0.0)]);
        } else {
            self.triangle([(current.r, u, 1.0), (point, u, 0.5), (outer, u, 1.0)]);
            self.triangle([(point, u, 0.5), (next.r, u, 1.0), (outer, u, 1.0)]);
        }
    }

    /// `at` counts vertices from the start of the array.
    fn move_vertex(&mut self, at: usize, position: Vector2) {
        if let Some(buffers) = &mut self.buffers {
            set(&mut buffers.vertices, at * 3, &[position.x, position.y]);
        }
    }

    /// `center` is the end point of the path and `cap` its two cap points.
    fn add_cap_geometry(
        &mut self,
        line_cap: StrokeLineCap,
        center: Vector2,
        cap: Sides,
        is_left: bool,
        start: bool,
        u: f64,
    ) {
        match line_cap {
            StrokeLineCap::Butt => {}
            StrokeLineCap::Round if start => {
                self.make_circular_sector(center, cap.r, cap.l, u, 0.5);
            }
            StrokeLineCap::Round => self.make_circular_sector(center, cap.l, cap.r, u, 0.5),
            StrokeLineCap::Square => {
                let across = sub(if start { cap.l } else { cap.r }, center);
                let along = Vector2::new(across.y, -across.x);
                let a = add(add(across, along), center);
                let b = add(sub(along, across), center);

                // Modify already existing vertices
                if start {
                    self.move_vertex(1, a);
                    self.move_vertex(0, b);
                    // The fourth vertex is on the right side when its v is 1
                    let is_right = |buffers: &&mut StrokeBuffers| buffers.uvs.get(7) == Some(&1.0);
                    let b_is_fourth = is_left || self.buffers.as_ref().is_some_and(is_right);
                    self.move_vertex(3, if b_is_fourth { b } else { a });
                } else if let Some(buffers) = &self.buffers {
                    let end = buffers.vertices.len() / 3;
                    self.move_vertex(end - 1, a);
                    self.move_vertex(end - 2, b);
                    self.move_vertex(end - 4, b);
                }
            }
        }
    }
}

impl SvgLoader {
    /// `SVGLoader.pointsToStroke( points, style, arcDivisions, minDistance )`:
    /// the triangles of a stroke along `points`, or `None` when there are
    /// none. A path whose last point equals its first is closed.
    ///
    /// Of the style, `stroke_width`, `stroke_line_join`, `stroke_line_cap` and
    /// `stroke_miter_limit` are read. `arc_divisions` is for round joins and
    /// caps, 12 by default in three; points closer than `min_distance`, 0.001
    /// by default there, are merged.
    pub fn points_to_stroke(
        points: &[Vector2],
        style: &SvgStyle,
        arc_divisions: usize,
        min_distance: f64,
    ) -> Option<BufferGeometry> {
        let mut buffers = StrokeBuffers::default();
        let count = Self::points_to_stroke_with_buffers(
            points,
            style,
            arc_divisions,
            min_distance,
            Some(&mut buffers),
            0,
        );
        if count == 0 {
            return None;
        }
        let mut geometry = BufferGeometry::new();
        for (name, values, item_size) in [
            ("position", buffers.vertices, 3),
            ("normal", buffers.normals, 3),
            ("uv", buffers.uvs, 2),
        ] {
            let values = values.into_iter().map(|v| v as f32).collect();
            geometry.set_attribute(name, BufferAttribute::new(values, item_size));
        }
        Some(geometry)
    }

    /// `SVGLoader.pointsToStrokeWithBuffers( … )`: writes the stroke into
    /// `buffers` from vertex `vertex_offset` on. Without buffers it only counts.
    ///
    /// The count returned is three's, which is three per vertex. As in three,
    /// square caps and the closing of a closed path adjust the vertices at the
    /// very start and end of the arrays, so strokes appended to one another
    /// come out right only with butt or round caps and open paths.
    pub fn points_to_stroke_with_buffers(
        points: &[Vector2],
        style: &SvgStyle,
        arc_divisions: usize,
        min_distance: f64,
        buffers: Option<&mut StrokeBuffers>,
        vertex_offset: usize,
    ) -> usize {
        // First ensure there are no duplicated points
        let mut points = remove_duplicated_points(points, min_distance);

        // A zero-length subpath is drawn as a dot with round or square caps,
        // aligned with the x-axis
        let is_zero_length = match points[..] {
            [_] => true,
            [a, b] => a.distance_to(&b) < min_distance,
            _ => false,
        };
        if is_zero_length && style.stroke_line_cap != StrokeLineCap::Butt {
            let point = points[0];
            points = vec![point, Vector2::new(point.x + min_distance, point.y)];
        }

        let num_points = points.len();
        if num_points < 2 {
            return 0;
        }
        let is_closed = points[0].equals(&points[num_points - 1]);

        let stroke_width2 = style.stroke_width / 2.0;
        let delta_u = 1.0 / (num_points - 1) as f64;

        // Get initial left and right stroke points
        let first = Sides::new(
            points[0],
            scale(get_normal(points[0], points[1]), stroke_width2),
        );
        let mut stroke = Stroke {
            buffers,
            at: vertex_offset,
            num_vertices: 0,
            arc_divisions,
            last: first,
            current: Sides::default(),
            next: Sides::default(),
            current_point: points[0],
            inner: Vector2::default(),
            outer: Vector2::default(),
            u0: 0.0,
            u1: 0.0,
        };

        let mut previous_point = points[0];
        let mut inner_side_modified = false;
        let mut join_is_on_left_side = false;
        let mut initial_join_is_on_left_side = false;
        let mut is_miter = false;

        for i in 1..num_points {
            let current_point = points[i];
            stroke.current_point = current_point;

            // Get next point
            let next_point = match points.get(i + 1) {
                // Skip duplicated initial point
                None if is_closed => Some(points[1]),
                next => next.copied(),
            };

            // Normal of previous segment
            let normal1 = get_normal(previous_point, current_point);
            stroke.current = Sides::new(current_point, scale(normal1, stroke_width2));
            stroke.u1 = stroke.u0 + delta_u;
            inner_side_modified = false;

            // The segment triangles are generated here if it is the ending
            // segment, or when two consecutive points are collinear
            let mut is_straight = true;

            if let Some(next_point) = next_point {
                // Normal of next segment
                let normal2 = get_normal(current_point, next_point);
                stroke.next = Sides::new(current_point, scale(normal2, stroke_width2));

                let is_left = normal1.dot(&sub(next_point, previous_point)) >= 0.0;
                join_is_on_left_side = is_left;
                if i == 1 {
                    initial_join_is_on_left_side = is_left;
                }

                let to_next = normalize(sub(next_point, current_point));
                let dot = normal1.dot(&to_next).abs();

                // If path is straight, don't create join
                if dot > f64::EPSILON {
                    is_straight = false;

                    // Compute inner and outer segment intersections
                    let miter_side = stroke_width2 / dot;
                    let previous = sub(current_point, previous_point);
                    let mut miter = previous;
                    miter.set_length(miter_side);
                    let miter = add(miter, scale(to_next, -miter_side));
                    let inner = Vector2::new(-miter.x, -miter.y);
                    let miter_length2 = miter.length();
                    let next = sub(next_point, current_point);
                    let (previous_length, next_length) = (previous.length(), next.length());
                    // Check that previous and next segments doesn't overlap
                    // with the innerPoint of intersection
                    inner_side_modified = -scale(previous, 1.0 / previous_length).dot(&inner)
                        < previous_length
                        && scale(next, 1.0 / next_length).dot(&inner) < next_length;

                    stroke.outer = add(miter, current_point);
                    stroke.inner = add(inner, current_point);

                    if inner_side_modified {
                        // in-loop fold detection to mitigate #25326: when the
                        // second triangle's signed area would flip, snap the
                        // inner point to the previous inner-side vertex
                        let reference = if is_left {
                            stroke.last.r
                        } else {
                            stroke.last.l
                        };
                        let fold_cross =
                            sub(stroke.outer, reference).cross(&sub(stroke.inner, reference));
                        if (is_left && fold_cross < 0.0) || (!is_left && fold_cross > 0.0) {
                            stroke.inner = reference;
                        }
                        if is_left {
                            stroke.next.r = stroke.inner;
                            stroke.current.r = stroke.inner;
                        } else {
                            stroke.next.l = stroke.inner;
                            stroke.current.l = stroke.inner;
                        }
                    } else {
                        // The segment triangles are generated here if there was
                        // overlapping
                        stroke.make_segment_triangles();
                    }

                    is_miter = false;
                    let miter_fraction = (stroke_width2 * style.stroke_miter_limit) / miter_length2;
                    match style.stroke_line_join {
                        StrokeLineJoin::Bevel => {
                            stroke.make_segment_with_bevel_join(is_left, inner_side_modified);
                        }
                        StrokeLineJoin::Round => {
                            stroke.create_segment_triangles_with_middle_section(
                                is_left,
                                inner_side_modified,
                            );
                            let (current, next, u) = (stroke.current, stroke.next, stroke.u1);
                            if is_left {
                                stroke.make_circular_sector(
                                    current_point,
                                    current.l,
                                    next.l,
                                    u,
                                    0.0,
                                );
                            } else {
                                stroke.make_circular_sector(
                                    current_point,
                                    next.r,
                                    current.r,
                                    u,
                                    1.0,
                                );
                            }
                        }
                        // The join miter length exceeds the miter limit
                        StrokeLineJoin::Miter if miter_fraction < 1.0 => {
                            stroke.make_segment_with_bevel_join(is_left, inner_side_modified);
                        }
                        StrokeLineJoin::MiterClip if miter_fraction < 1.0 => {
                            stroke.create_segment_triangles_with_middle_section(
                                is_left,
                                inner_side_modified,
                            );
                            stroke.make_miter_clip_join(is_left, miter_fraction);
                        }
                        StrokeLineJoin::Miter | StrokeLineJoin::MiterClip => {
                            stroke.make_miter_join(is_left, inner_side_modified);
                            is_miter = true;
                        }
                    }
                }
            }
            if is_straight {
                stroke.make_segment_triangles();
            }

            if !is_closed && i == num_points - 1 {
                // Start line endcap
                stroke.add_cap_geometry(
                    style.stroke_line_cap,
                    points[0],
                    first,
                    join_is_on_left_side,
                    true,
                    stroke.u0,
                );
            }

            // Increment loop variables
            stroke.u0 = stroke.u1;
            previous_point = current_point;
            stroke.last = stroke.next;
        }

        if !is_closed {
            // Ending line endcap
            stroke.add_cap_geometry(
                style.stroke_line_cap,
                stroke.current_point,
                stroke.current,
                join_is_on_left_side,
                false,
                stroke.u1,
            );
        } else if inner_side_modified {
            // Modify path first segment vertices to adjust to the segments
            // inner and outer intersections
            let same_side = initial_join_is_on_left_side == join_is_on_left_side;
            let (last_outer, last_inner) = if same_side {
                (stroke.outer, stroke.inner)
            } else {
                (stroke.inner, stroke.outer)
            };
            if is_miter || same_side {
                let (inner_at, outer_at) = if join_is_on_left_side { (0, 1) } else { (1, 0) };
                stroke.move_vertex(inner_at, last_inner);
                stroke.move_vertex(3, last_inner);
                if is_miter {
                    stroke.move_vertex(outer_at, last_outer);
                }
            }
        }

        // Second fix for #25326: Scan for remaining flipped (CW) triangles and
        // collapse them to degenerated ones. This is safe and leaves no "holes"
        // in the stroke because the flipped triangle's area is covered by
        // neighbouring (CCW) triangles.
        let written = vertex_offset * 3..stroke.at * 3;
        if let Some(buffers) = stroke.buffers {
            for t in buffers.vertices[written].as_chunks_mut::<9>().0 {
                let triangle = [0, 3, 6].map(|i| Vector2::new(t[i], t[i + 1]));
                if shape_utils::area(&triangle) < 0.0 {
                    t[3] = t[0];
                    t[4] = t[1];
                }
            }
        }

        stroke.num_vertices
    }
}
