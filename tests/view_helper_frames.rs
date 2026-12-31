//! `ViewHelper`, `RapierHelper` and an empty `OctreeHelper` through the real
//! renderer. No three.js page that this port grades uses them, so the checks are pixels worked out from
//! the scene: nothing here is derived from an image. `tests/helpers_core.rs`
//! compares the rest of the classes with three's own.

use three_rs::addons::helpers::{
    DebugRenderBuffers, OctreeHelper, RapierHelper, ViewHelper, ViewHelperLabelStyle,
};
use three_rs::addons::math::Octree;
use three_rs::loaders::FontLoader;
use three_rs::testing::three_js_dir;
use three_rs::{Color, PerspectiveCamera, Renderer, RendererParameters, Scene};

const SIZE: usize = 256;
const BACKGROUND: [u8; 3] = [0x40, 0x80, 0xc0];

struct Frame(Vec<u8>);

impl Frame {
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * SIZE + x) * 4;
        [self.0[i], self.0[i + 1], self.0[i + 2]]
    }

    #[track_caller]
    fn check(&self, what: &str, (x, y): (usize, usize), expected: [u8; 3]) {
        let actual = self.at(x, y);
        let near = actual
            .iter()
            .zip(expected)
            .all(|(&a, e)| a.abs_diff(e) <= 2);
        assert!(near, "{what} at ({x}, {y}): {actual:?}, not {expected:?}");
    }
}

fn renderer() -> Renderer {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(1.0);
    renderer.set_size(SIZE as f64, SIZE as f64);
    renderer.auto_clear = false;
    renderer
}

fn scene() -> Scene {
    let mut scene = Scene::new();
    let [r, g, b] = BACKGROUND.map(u32::from);
    scene.set_background(Color::from_hex(r << 16 | g << 8 | b));
    scene
}

/// A camera on +Z, so that X is right, Y is up and Z points at the viewer.
fn camera() -> PerspectiveCamera {
    let camera = PerspectiveCamera::new(50.0, 1.0, 0.1, 100.0);
    camera.node.borrow_mut().position.z = 5.0;
    camera
}

fn frame(renderer: &mut Renderer, scene: &Scene, helper: &mut ViewHelper) -> Frame {
    let mut camera = camera();
    renderer.clear(true, true);
    renderer.render(scene, &mut camera);
    helper.render(renderer, &camera.node.borrow());
    let viewport = renderer.viewport();
    assert_eq!(
        [viewport.x, viewport.y, viewport.z, viewport.w],
        [0.0, 0.0, SIZE as f64, SIZE as f64],
        "the viewport is put back"
    );
    Frame(renderer.read_canvas_pixels().unwrap().2)
}

/// The helper's square is the bottom right quarter, 32 pixels to a unit, with
/// its origin at (192, 192).
#[test]
fn view_helper_draws_over_the_scene_in_its_corner() {
    let mut renderer = renderer();
    let scene = scene();
    let mut helper = ViewHelper::new(SIZE as f64, SIZE as f64);

    let plain = frame(&mut renderer, &scene, &mut helper);
    plain.check("+X", (224, 192), [0xff, 0x44, 0x66]);
    plain.check("+Y", (192, 160), [0x88, 0xff, 0x44]);
    plain.check("+Z", (192, 192), [0x44, 0x88, 0xff]);
    // Black at an opacity of 0.2 over what the scene drew. The blend is in the
    // linear working space, or in sRGB if the canvas is drawn to directly.
    let negative = plain.at(160, 192);
    assert!(
        negative
            .iter()
            .zip(BACKGROUND)
            .all(|(&a, b)| a < b && a > b / 2),
        "-X darkens the scene: {negative:?}"
    );
    for y in 0..SIZE {
        for x in 0..SIZE {
            if x < 128 || y < 128 {
                plain.check("the scene", (x, y), BACKGROUND);
            }
        }
    }

    // An upright letter: `I` in the middle of the disc, and only there.
    let font = FontLoader::new()
        .load(three_js_dir().join("examples/fonts/helvetiker_bold.typeface.json"))
        .unwrap();
    let mut style = ViewHelperLabelStyle::default();
    style.font = Some(font);
    helper.set_label_style(style);
    helper.set_labels(Some("I"), None, None);
    let labelled = frame(&mut renderer, &scene, &mut helper);
    // Two and a half pixels wide, so its edges blend with the disc.
    let label = labelled.at(224, 192);
    assert!(label[0] < 0x80, "the label is black: {label:?}");
    labelled.check("beside the label", (219, 192), [0xff, 0x44, 0x66]);
    labelled.check("beside the label", (229, 192), [0xff, 0x44, 0x66]);
    labelled.check("+Y has no label", (192, 160), [0x88, 0xff, 0x44]);

    helper.location.left = Some(0.0);
    helper.location.top = Some(0.0);
    let moved = frame(&mut renderer, &scene, &mut helper);
    moved.check("+Y, top left", (64, 32), [0x88, 0xff, 0x44]);
    moved.check("the old corner", (224, 192), BACKGROUND);
}

/// A helper that has not been updated draws nothing, and then its lines change
/// in number from one frame to the next.
#[test]
fn line_helpers_render_empty_and_then_their_lines() {
    let mut renderer = renderer();
    let scene = scene();
    let helper = RapierHelper::new();
    scene.add(&helper.node);
    // An octree with nothing in it has no boxes to draw either.
    let octree_helper = OctreeHelper::new(&Octree::new(), Color::from_hex(0xffff00));
    scene.add(&octree_helper.node);
    let mut draw = || {
        renderer.clear(true, true);
        renderer.render(&scene, &mut camera());
        Frame(renderer.read_canvas_pixels().unwrap().2)
    };
    let green =
        |frame: &Frame, column: usize| (0..SIZE).any(|y| frame.at(column, y) == [0, 0xff, 0]);

    let empty = draw();
    for y in 0..SIZE {
        for x in 0..SIZE {
            empty.check("nothing drawn", (x, y), BACKGROUND);
        }
    }

    let line = |y: f32| [-9.0, y, 0.0, 9.0, y, 0.0];
    let color = [0.0, 1.0, 0.0, 1.0];
    helper.update(DebugRenderBuffers {
        vertices: line(0.013).to_vec(),
        colors: color.repeat(2),
    });
    let one = draw();
    assert!(green(&one, 40) && green(&one, 200));

    helper.update(DebugRenderBuffers {
        vertices: [line(0.013), line(1.0)].concat(),
        colors: color.repeat(4),
    });
    let two = draw();
    let rows = (0..SIZE)
        .filter(|&y| two.at(128, y) == [0, 0xff, 0])
        .count();
    assert_eq!(rows, 2, "one row of pixels for each line");
}
