//! Port of `three.js/examples/jsm/helpers/AnimationPathHelper.js`.

use std::rc::Rc;

use crate::animation::{AnimationClip, KeyframeTrack};
use crate::core::{BufferAttribute, BufferGeometry, Object3D, ObjectRef};
use crate::materials::{LineBasicNodeMaterial, PointsNodeMaterial};
use crate::math::{Color, Matrix4};
use crate::objects::{Line, Points};

/// `new AnimationPathHelper()`'s `options`.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct AnimationPathHelperOptions {
    /// `options.color` — the path's colour.
    pub color: Color,
    /// `options.markerColor` — the keyframe markers' colour.
    pub marker_color: Color,
    /// `options.divisions` — how many samples the path is drawn with.
    pub divisions: usize,
    /// `options.showMarkers` — whether to mark the keyframes.
    pub show_markers: bool,
    /// `options.markerSize`. It only sets the points material's `size`: a
    /// WebGPU point is one pixel whatever that is, in three as here.
    pub marker_size: f64,
}

impl Default for AnimationPathHelperOptions {
    fn default() -> Self {
        Self {
            color: Color::from_hex(0x00ff00),
            marker_color: Color::from_hex(0xff0000),
            divisions: 100,
            show_markers: true,
            marker_size: 5.0,
        }
    }
}

/// `class AnimationPathHelper extends Object3D` — the path an
/// [`AnimationClip`] moves an object along, with a marker at each keyframe.
///
/// # The object's track
///
/// Three looks for the track named `object.uuid + '.position'`. The port's
/// objects have no uuid, and its clips name an object by its `name`, as
/// three's `GLTFLoader` does for every node that has one; so this looks for
/// `object.name + '.position'`. With no such track it prints a warning and
/// the helper stays empty.
///
/// # The `updateMatrixWorld` override
///
/// Three follows the object's parent in an `updateMatrixWorld()` override,
/// which the port's traversal cannot call, so it is
/// [`update_matrix_world`](Self::update_matrix_world) here, as for the helpers
/// of [`crate::helpers`]: call it each frame before the render if the parent
/// moves. `new` runs it once. Three's `root` and `clip` fields are not kept,
/// as nothing reads them after the constructor.
pub struct AnimationPathHelper {
    /// The `Object3D` itself: what is added to the scene.
    pub node: ObjectRef,
    /// `AnimationPathHelper.object`.
    pub object: ObjectRef,
    /// `AnimationPathHelper.line`, or `None` if the clip does not move the
    /// object.
    pub line: Option<ObjectRef>,
    /// `AnimationPathHelper.points`, or `None` without markers.
    pub points: Option<ObjectRef>,
}

impl AnimationPathHelper {
    /// `new AnimationPathHelper( root, clip, object, options )`, without the
    /// `root` three only stores.
    pub fn new(
        clip: &AnimationClip,
        object: &ObjectRef,
        options: &AnimationPathHelperOptions,
    ) -> Self {
        let node = Object3D::new_node();
        {
            let mut helper = node.borrow_mut();
            helper.object_type = "AnimationPathHelper";
            // `update_matrix_world()` is the only writer of the world matrix.
            helper.matrix_world_auto_update = false;
        }
        let mut helper = Self {
            node,
            object: object.clone(),
            line: None,
            points: None,
        };

        let name = object.borrow().name.clone();
        let target_name = format!("{name}.position");
        let Some(track) = clip
            .tracks
            .iter()
            .find(|track| track.name == target_name && track.get_value_size() == 3)
        else {
            eprintln!(
                "three-rs: AnimationPathHelper: No position track found for object \"{name}\""
            );
            return helper;
        };

        let line = Line::new(
            path_geometry(sample_track(track, clip.duration, options.divisions)),
            LineBasicNodeMaterial::line(options.color),
        );
        helper.node.add(&line);
        helper.line = Some(line);

        if options.show_markers {
            // `new PointsMaterial( { color, size, sizeAttenuation: false } )`,
            // whose `transparent` is false where a `PointsNodeMaterial`'s own
            // default is true.
            let mut material = PointsNodeMaterial::points();
            material.color = options.marker_color;
            material.size = options.marker_size;
            material.size_attenuation = false;
            material.transparent = false;

            let values = track.values.iter().map(|&v| v as f32).collect();
            let points = Points::new(path_geometry(values), material);
            helper.node.add(&points);
            helper.points = Some(points);
        }

        // Sync matrix with object's parent
        helper.node.borrow_mut().matrix_auto_update = false;
        helper.update_matrix_world(false);

        helper
    }

    /// `AnimationPathHelper.updateMatrixWorld( force )`: puts the helper in
    /// the space of the object's parent, wherever in the scene it is itself.
    pub fn update_matrix_world(&self, force: bool) {
        let matrix = match self.object.parent() {
            Some(parent) => {
                parent.update_world_matrix(true, false);
                let matrix_world = parent.borrow().matrix_world;
                matrix_world
            }
            None => Matrix4::identity(),
        };
        {
            let mut helper = self.node.borrow_mut();
            helper.matrix = matrix;
            helper.matrix_world = matrix;
        }

        for child in self.node.children() {
            child.update_matrix_world(force);
        }
    }

    /// `AnimationPathHelper.setColor( color )`.
    pub fn set_color(&self, color: Color) {
        set_material_color(self.line.as_ref(), color);
    }

    /// `AnimationPathHelper.setMarkerColor( color )`.
    pub fn set_marker_color(&self, color: Color) {
        set_material_color(self.points.as_ref(), color);
    }
}

fn set_material_color(object: Option<&ObjectRef>, color: Color) {
    if let Some(object) = object {
        if let Some(material) = object.borrow_mut().payload.material_mut() {
            material.color = color;
        }
    }
}

/// `_sampleTrack()`.
fn sample_track(track: &KeyframeTrack, duration: f64, divisions: usize) -> Vec<f32> {
    let mut positions = Vec::with_capacity((divisions + 1) * 3);
    let Some(mut interpolant) = track.create_interpolant(None) else {
        return positions;
    };
    for i in 0..=divisions {
        let t = i as f64 / divisions as f64 * duration;
        positions.extend(interpolant.evaluate(t)[..3].iter().map(|&v| v as f32));
    }
    positions
}

fn path_geometry(positions: Vec<f32>) -> Rc<BufferGeometry> {
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", BufferAttribute::new(positions, 3));
    Rc::new(geometry)
}
