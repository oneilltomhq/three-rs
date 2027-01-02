//! Port of `three.js/examples/jsm/helpers/ViewHelper.js`.

use std::f64::consts::{PI, TAU};
use std::rc::Rc;

use crate::addons::controls::PointerEvent;
use crate::cameras::OrthographicCamera;
use crate::core::{Object3D, ObjectRef, Raycaster};
use crate::extras::shape_utils;
use crate::geometries::cylinder_geometry;
use crate::loaders::{Font, TextDirection};
use crate::materials::{MeshBasicNodeMaterial, SpriteNodeMaterial};
use crate::math::{Color, ColorSpace, Euler, Quaternion, Vector2, Vector3, Vector4};
use crate::media::{Canvas2d, Path2d};
use crate::objects::{Mesh, Scene, Sprite};
use crate::renderer::Renderer;
use crate::textures::Texture;
use crate::utils::warn_once;

/// The helper's size, in logical pixels.
const DIM: f64 = 128.0;
/// turn rate in angles per second
const TURN_RATE: f64 = TAU;

const COLOR_X: u32 = 0xff4466;
const COLOR_Y: u32 = 0x88ff44;
const COLOR_Z: u32 = 0x4488ff;
const COLOR_NEGATIVE: u32 = 0x000000;

/// `ViewHelper.location`: where in the canvas the helper is drawn. `left`
/// wins over `right` and `top` over `bottom` when set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewHelperLocation {
    /// `location.top`.
    pub top: Option<f64>,
    /// `location.right`.
    pub right: f64,
    /// `location.bottom`.
    pub bottom: f64,
    /// `location.left`.
    pub left: Option<f64>,
}

/// What [`ViewHelper::set_label_style`] sets: three's
/// `setLabelStyle( font, color, radius )`.
///
/// Three's `font` is a CSS font, `'24px Arial'` by default, which the browser
/// finds and draws. Nothing here has fonts to look up, so the font is a
/// typeface the caller loads with
/// [`FontLoader`](crate::loaders::FontLoader), and without one the labels
/// are left out, with a warning.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ViewHelperLabelStyle {
    /// The typeface.
    pub font: Option<Font>,
    /// The font's size, in pixels of the 64-pixel sprite.
    pub font_size: f64,
    /// The labels' colour.
    pub color: Color,
    /// The radius of the disc behind a label, labelled or not.
    pub radius: f64,
}

impl Default for ViewHelperLabelStyle {
    fn default() -> Self {
        Self {
            font: None,
            font_size: 24.0,
            color: Color::from_hex(0x000000),
            radius: 14.0,
        }
    }
}

/// The axis each of the six sprites stands for: its position, and the
/// rotation of a camera that looks at the origin from there. In the order
/// three adds them: +X, +Y, +Z, -X, -Y, -Z.
const AXES: [([f64; 3], [f64; 3]); 6] = [
    ([1.0, 0.0, 0.0], [0.0, PI * 0.5, 0.0]),
    ([0.0, 1.0, 0.0], [-PI * 0.5, 0.0, 0.0]),
    ([0.0, 0.0, 1.0], [0.0, 0.0, 0.0]),
    ([-1.0, 0.0, 0.0], [0.0, -PI * 0.5, 0.0]),
    ([0.0, -1.0, 0.0], [PI * 0.5, 0.0, 0.0]),
    ([0.0, 0.0, -1.0], [0.0, PI, 0.0]),
];

/// `class ViewHelper extends Object3D` — the camera's orientation as a small
/// axes widget in a corner of the canvas. A click on the end of an axis turns
/// the camera to look along it.
///
/// ```no_run
/// # use three_rs::addons::controls::PointerEvent;
/// # use three_rs::addons::helpers::ViewHelper;
/// # fn frame(
/// #     renderer: &mut three_rs::Renderer, scene: &three_rs::Scene,
/// #     camera: &mut three_rs::PerspectiveCamera, delta: f64, click: Option<PointerEvent>,
/// #     helper: &mut ViewHelper,
/// # ) {
/// // once: `renderer.auto_clear = false;`, so the helper's render keeps the scene's
/// if let Some(event) = click {
///     helper.handle_click(&event, &camera.node.borrow());
/// }
/// if helper.animating() {
///     helper.update(delta, &mut camera.node.borrow_mut());
/// }
/// renderer.clear(true, true);
/// renderer.render(scene, &mut *camera);
/// helper.render(renderer, &camera.node.borrow());
/// # }
/// ```
///
/// # Divergences
///
/// - Three holds the camera. The application owns it here, so each method that
///   needs it takes its `Object3D`: `camera.node` of a `PerspectiveCamera`,
///   `camera.object` of an `OrthographicCamera`.
/// - Three reads the canvas' size from its DOM element. The host calls
///   [`set_element_size`](Self::set_element_size), as it does for the
///   controls, and a [`PointerEvent`] is relative to the element.
/// - The labels need a font: see [`ViewHelperLabelStyle`].
/// - The three negative ends share one material in three and have a clone each
///   here. They look the same, and nothing changes them.
pub struct ViewHelper {
    /// The `Object3D` itself: the axes and their ends. Do not add it to a
    /// scene; [`render`](Self::render) draws it on its own.
    pub node: ObjectRef,
    /// `ViewHelper.center` — the point the camera turns around.
    pub center: Vector3,
    /// `ViewHelper.location`.
    pub location: ViewHelperLocation,
    /// `node` as `renderer.render()`'s first argument.
    scene: Scene,
    ortho_camera: OrthographicCamera,
    element_size: Vector2,
    /// `_interactiveObjects`, in the order of [`AXES`].
    ends: [ObjectRef; 6],
    labels: [Option<String>; 3],
    label_style: ViewHelperLabelStyle,
    animating: bool,
    target_quaternion: Quaternion,
    q1: Quaternion,
    q2: Quaternion,
    radius: f64,
}

impl ViewHelper {
    /// `new ViewHelper( camera, domElement )`, for a canvas of `width` by
    /// `height` logical pixels.
    pub fn new(width: f64, height: f64) -> Self {
        let mut ortho_camera = OrthographicCamera::new(-2.0, 2.0, 2.0, -2.0, 0.0, 4.0);
        ortho_camera.object.position.set(0.0, 0.0, 2.0);
        // Three leaves this to the first render, and a click before it misses.
        ortho_camera.update_matrix_world();

        let mut geometry = cylinder_geometry(0.04, 0.04, 0.8, 5);
        geometry.rotate_z(-PI / 2.0);
        geometry.translate(0.4, 0.0, 0.0);
        let geometry = Rc::new(geometry);

        let node = Object3D::new_node();
        let axis = |color, rotation: [f64; 3]| {
            let mut material = MeshBasicNodeMaterial::new();
            material.color = Color::from_hex(color);
            let mesh = Mesh::new(Rc::clone(&geometry), material);
            let [x, y, z] = rotation;
            mesh.borrow_mut().set_rotation(x, y, z);
            node.add(&mesh);
        };
        axis(COLOR_X, [0.0, 0.0, 0.0]);
        axis(COLOR_Z, [0.0, -PI / 2.0, 0.0]);
        axis(COLOR_Y, [0.0, 0.0, PI / 2.0]);

        let label_style = ViewHelperLabelStyle::default();
        let colors = [COLOR_X, COLOR_Y, COLOR_Z];
        let ends = std::array::from_fn(|i| {
            let color = colors.get(i).copied();
            let mut material = sprite_material(color.unwrap_or(COLOR_NEGATIVE), None, &label_style);
            if color.is_none() {
                material.opacity = 0.2;
            }
            let sprite = Sprite::new(material);
            let [x, y, z] = AXES[i].0;
            sprite.borrow_mut().position.set(x, y, z);
            node.add(&sprite);
            sprite
        });

        let scene = Scene::new();
        scene.add(&node);

        Self {
            node,
            center: Vector3::ZERO,
            location: ViewHelperLocation::default(),
            scene,
            ortho_camera,
            element_size: Vector2::new(width, height),
            ends,
            labels: [None, None, None],
            label_style,
            animating: false,
            target_quaternion: Quaternion::default(),
            q1: Quaternion::default(),
            q2: Quaternion::default(),
            radius: 0.0,
        }
    }

    /// The canvas' `offsetWidth` and `offsetHeight`, in logical pixels. Call
    /// it when the canvas is resized.
    pub fn set_element_size(&mut self, width: f64, height: f64) {
        self.element_size = Vector2::new(width, height);
    }

    /// `ViewHelper.animating`: a click has started a turn that
    /// [`update`](Self::update) has not finished.
    pub fn animating(&self) -> bool {
        self.animating
    }

    /// The square of the canvas the helper is drawn in, as the `x, y, width,
    /// height` of [`Renderer::set_viewport`].
    pub fn viewport(&self) -> Vector4 {
        let location = self.location;
        let x = location
            .left
            .unwrap_or(self.element_size.x - DIM - location.right);
        let y = location
            .top
            .unwrap_or(self.element_size.y - DIM - location.bottom);
        Vector4::new(x, y, DIM, DIM)
    }

    /// Turns the axes to what `camera` sees of them. [`render`](Self::render)
    /// does this first.
    pub fn update_matrix_world(&self, camera: &Object3D) {
        let mut quaternion = camera.quaternion;
        quaternion.invert();
        self.node
            .borrow_mut()
            .set_rotation_from_quaternion(&quaternion);
        self.node.update_matrix_world(false);
    }

    /// `ViewHelper.render( renderer )`: draws the helper over what the canvas
    /// holds. `renderer.auto_clear` has to be off, as in three, or this clears
    /// the canvas first.
    pub fn render(&mut self, renderer: &mut Renderer, camera: &Object3D) {
        self.update_matrix_world(camera);

        renderer.clear_depth();

        let previous = renderer.viewport();
        let viewport = self.viewport();
        renderer.set_viewport(viewport.x, viewport.y, viewport.z, viewport.w);

        renderer.render(&self.scene, &mut self.ortho_camera);

        renderer.set_viewport(previous.x, previous.y, previous.z, previous.w);
    }

    /// `ViewHelper.handleClick( event )`: starts turning `camera` if the click
    /// is on the end of an axis, and returns whether it was. A click during a
    /// turn is ignored.
    pub fn handle_click(&mut self, event: &PointerEvent, camera: &Object3D) -> bool {
        if self.animating {
            return false;
        }

        let viewport = self.viewport();
        let mouse = Vector2::new(
            ((event.client_x - viewport.x) / DIM) * 2.0 - 1.0,
            -((event.client_y - viewport.y) / DIM) * 2.0 + 1.0,
        );

        let mut raycaster = Raycaster::default();
        raycaster.set_from_camera(&mouse, &self.ortho_camera);
        let intersects = raycaster.intersect_objects(&self.ends, true);

        let Some(end) = intersects.first().and_then(|hit| {
            self.ends
                .iter()
                .position(|end| ObjectRef::ptr_eq(end, &hit.object))
        }) else {
            return false;
        };

        self.prepare_animation_data(end, camera);
        self.animating = true;
        true
    }

    /// `ViewHelper.setLabels( labelX, labelY, labelZ )`. Set a font with
    /// [`set_label_style`](Self::set_label_style) first.
    pub fn set_labels(
        &mut self,
        label_x: Option<&str>,
        label_y: Option<&str>,
        label_z: Option<&str>,
    ) {
        self.labels = [label_x, label_y, label_z].map(|label| label.map(str::to_owned));
        self.update_labels();
    }

    /// `ViewHelper.setLabelStyle( font, color, radius )`. As in three, the
    /// radius is that of the three positive ends only.
    pub fn set_label_style(&mut self, style: ViewHelperLabelStyle) {
        self.label_style = style;
        self.update_labels();
    }

    /// `ViewHelper.update( delta )`: turns `camera` by up to `delta` seconds'
    /// worth of a full turn a second. Call it while
    /// [`animating`](Self::animating).
    pub fn update(&mut self, delta: f64, camera: &mut Object3D) {
        let step = delta * TURN_RATE;

        // animate position by doing a slerp and then scaling the position on
        // the unit sphere

        self.q1.rotate_towards(&self.q2, step);
        let mut position = Vector3::new(0.0, 0.0, 1.0);
        position
            .apply_quaternion(&self.q1)
            .multiply_scalar(self.radius)
            .add(&self.center);
        camera.position = position;

        // animate orientation

        let mut quaternion = camera.quaternion;
        quaternion.rotate_towards(&self.target_quaternion, step);
        camera.set_rotation_from_quaternion(&quaternion);

        if self.q1.angle_to(&self.q2) == 0.0 {
            self.animating = false;
        }
    }

    /// `_prepareAnimationData( object, focusPoint )`.
    fn prepare_animation_data(&mut self, end: usize, camera: &Object3D) {
        let ([x, y, z], [rx, ry, rz]) = AXES[end];
        self.target_quaternion
            .set_from_euler(&Euler::new(rx, ry, rz));

        self.radius = camera.position.distance_to(&self.center);
        let mut target_position = Vector3::new(x, y, z);
        target_position
            .multiply_scalar(self.radius)
            .add(&self.center);

        let mut dummy = Object3D {
            position: self.center,
            ..Object3D::default()
        };
        dummy.look_at(&camera.position);
        self.q1 = dummy.quaternion;
        dummy.look_at(&target_position);
        self.q2 = dummy.quaternion;
    }

    /// `_updateLabels()`.
    fn update_labels(&self) {
        let colors = [COLOR_X, COLOR_Y, COLOR_Z];
        for ((end, color), label) in self.ends.iter().zip(colors).zip(&self.labels) {
            if let Some(material) = end.borrow_mut().payload.material_mut() {
                *material = sprite_material(color, label.as_deref(), &self.label_style);
            }
        }
    }
}

/// `getSpriteMaterial( color, text, options )`: a disc, with `text` on it.
fn sprite_material(
    color: u32,
    text: Option<&str>,
    style: &ViewHelperLabelStyle,
) -> SpriteNodeMaterial {
    let mut context = Canvas2d::new(64, 64);

    // `context.arc( 32, 32, radius, 0, 2 * Math.PI )`, in chords that stay
    // within a hundredth of a pixel of it at the default radius.
    let mut disc = Path2d::new();
    for i in 0..128 {
        let (sin, cos) = (TAU * f64::from(i) / 128.0).sin_cos();
        disc.line_to(32.0 + style.radius * cos, 32.0 + style.radius * sin);
    }
    disc.close_path();
    context.fill(&disc, rgb(color));

    if let Some(text) = text.filter(|text| !text.is_empty()) {
        if let Some(font) = &style.font {
            let path = text_path(text, font, style.font_size, 32.0, 41.0);
            context.fill(&path, rgb(style.color.get_hex(ColorSpace::Srgb)));
        } else {
            warn_once(
                "ViewHelper: the labels need a font. Set `ViewHelperLabelStyle::font` with \
                 `set_label_style`.",
            );
        }
    }

    let texture = Texture::new(context.width(), context.height(), Some(context.pixels()));
    texture.set_color_space(ColorSpace::Srgb);

    let mut material = SpriteNodeMaterial::sprite();
    material.map = Some(texture);
    material
}

fn rgb(hex: u32) -> [u8; 3] {
    let [_, r, g, b] = hex.to_be_bytes();
    [r, g, b]
}

/// The outlines `context.fillText( text, x, y )` fills with
/// `textAlign = 'center'`: `x` is the middle of the line and `y` its baseline.
fn text_path(text: &str, font: &Font, size: f64, x: f64, y: f64) -> Path2d {
    let number = |value: &serde_json::Value| value.as_f64().unwrap_or(0.0);
    let glyphs = &font.data["glyphs"];
    let advance: f64 = text
        .chars()
        .filter_map(|c| glyphs.get(c.to_string()).or_else(|| glyphs.get("?")))
        .map(|glyph| number(&glyph["ha"]))
        .sum();
    let left = x - advance * size / number(&font.data["resolution"]) / 2.0;

    let mut path = Path2d::new();
    let mut contour = |mut points: Vec<Vector2>, clockwise: bool| {
        // The canvas fills by winding, so a hole has to turn the other way.
        if shape_utils::is_clock_wise(&points) != clockwise {
            points.reverse();
        }
        for (i, point) in points.iter().enumerate() {
            let (x, y) = (left + point.x, y - point.y);
            if i == 0 {
                path.move_to(x, y);
            } else {
                path.line_to(x, y);
            }
        }
        path.close_path();
    };
    for shape in font.generate_shapes(text, size, TextDirection::Ltr) {
        let points = shape.extract_points(12);
        contour(points.shape, false);
        for hole in points.holes {
            contour(hole, true);
        }
    }
    path
}
