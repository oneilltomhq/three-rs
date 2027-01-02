//! Dashed lines through the real renderer: `LineDashedNodeMaterial` on a
//! `Line`, and a dashed `Line2`, read back and checked against the dash
//! pattern worked out from the geometry alone.
//!
//! The camera is `tests/renderer_lines.rs`': `OrthographicCamera( 0, W, H, 0,
//! -1, 1 )`, one world unit per pixel. Every line here runs along +x from
//! `x = 4`, a pixel *edge*, so the centre of column `c` is `c + 0.5 - 4` along
//! the line: half a unit from every dash boundary, where no interpolation
//! error can move a pixel across one. A pixel is drawn when
//! `mod( distance * scale + dashOffset, dashSize + gapSize ) <= dashSize`.
//!
//! What this catches that the WGSL gate (`tests/nodes_line_dashes.rs`) cannot:
//! the `lineDistance` and `instanceDistance*` attributes reaching their vertex
//! buffers, and the four dash uniforms being uploaded, and uploaded again when
//! the material changes between frames.

use std::rc::Rc;

use three_rs::addons::lines::{Line2, LineGeometry};
use three_rs::core::{BufferGeometry, ObjectRef};
use three_rs::{
    Color, Line, MeshBasicNodeMaterial, OrthographicCamera, Renderer, RendererParameters, Scene,
    Vector3,
};

const W: usize = 64;
const H: usize = 64;

/// The line's two ends, on pixel edges, and the world `y` of the row centre it
/// runs along.
const START: f64 = 4.0;
const END: f64 = 60.0;
const Y: f64 = 32.5;

fn hairline(material: MeshBasicNodeMaterial) -> ObjectRef {
    let mut geometry = BufferGeometry::new();
    geometry.set_from_points(&[Vector3::new(START, Y, 0.0), Vector3::new(END, Y, 0.0)]);
    let line = Line::new(Rc::new(geometry), material);
    Line::compute_line_distances(&line);
    line
}

/// A fat line four pixels wide, centred on the pixel edge `y = 32`: rows
/// `H - 34` to `H - 31`.
fn fat(mut material: MeshBasicNodeMaterial) -> ObjectRef {
    material.linewidth = 4.0;
    let mut geometry = LineGeometry::new();
    geometry.set_positions(&[START as f32, 32.0, 0.0, END as f32, 32.0, 0.0]);
    let line = Line2::new(&geometry, material);
    Line2::compute_line_distances(&line);
    line
}

struct Frame {
    scene: Scene,
    camera: OrthographicCamera,
    renderer: Renderer,
}

impl Frame {
    fn new(object: &ObjectRef) -> Self {
        let mut scene = Scene::new();
        scene.set_background(Color::from_hex(0x000000));
        scene.add(object);
        let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
        renderer.set_pixel_ratio(1.0);
        renderer.set_size(W as f64, H as f64);
        Frame {
            scene,
            camera: OrthographicCamera::new(0.0, W as f64, H as f64, 0.0, -1.0, 1.0),
            renderer,
        }
    }

    /// Render, and return which columns of `row` are lit.
    fn row(&mut self, row: usize) -> Vec<bool> {
        self.renderer.render(&self.scene, &mut self.camera);
        let (w, h, pixels) = self.renderer.read_canvas_pixels().unwrap();
        assert_eq!((w as usize, h as usize), (W, H));
        (0..W)
            .map(|column| {
                let at = (row * W + column) * 4;
                match [pixels[at], pixels[at + 1], pixels[at + 2]] {
                    [255, 255, 255] => true,
                    [0, 0, 0] => false,
                    other => panic!("pixel ({column}, {row}) is {other:?}"),
                }
            })
            .collect()
    }
}

/// The row a world `y` lands on.
fn row_of(y: f64) -> usize {
    H - 1 - (y - 0.5).round() as usize
}

/// Whether the centre of `column` is in a dash.
fn in_dash(column: usize, scale: f64, offset: f64, dash: f64, gap: f64) -> bool {
    let distance = (column as f64 + 0.5 - START) * scale + offset;
    distance.rem_euclid(dash + gap) <= dash
}

/// Every column whose centre is on the line, less the first and the last: a
/// hairline's end pixels belong to the diamond-exit rule, not to the dash.
fn interior() -> std::ops::Range<usize> {
    START as usize + 1..END as usize - 1
}

#[track_caller]
fn assert_pattern(lit: &[bool], scale: f64, offset: f64, dash: f64, gap: f64, what: &str) {
    for column in interior() {
        assert_eq!(
            lit[column],
            in_dash(column, scale, offset, dash, gap),
            "{what}: column {column} of {}",
            lit.iter()
                .map(|&on| if on { '#' } else { '.' })
                .collect::<String>()
        );
    }
    assert!(
        !lit[START as usize - 2] && !lit[END as usize + 1],
        "{what}: past the ends"
    );
}

/// `new LineDashedNodeMaterial()`: dashes of 3, gaps of 1.
#[test]
fn a_dashed_line_draws_three_on_one_off() {
    let line = hairline(MeshBasicNodeMaterial::line_dashed(Color::from_hex(
        0xffffff,
    )));
    let lit = Frame::new(&line).row(row_of(Y));
    assert_pattern(&lit, 1.0, 0.0, 3.0, 1.0, "default dash");
    assert!(interior().any(|column| !lit[column]), "no gap was cut");
}

/// Without `computeLineDistances()` there is no `lineDistance` attribute,
/// every distance reads 0, and the line is solid, as three's is.
#[test]
fn a_dashed_material_without_distances_draws_solid() {
    let mut geometry = BufferGeometry::new();
    geometry.set_from_points(&[Vector3::new(START, Y, 0.0), Vector3::new(END, Y, 0.0)]);
    let line = Line::new(
        Rc::new(geometry),
        MeshBasicNodeMaterial::line_dashed(Color::from_hex(0xffffff)),
    );
    let lit = Frame::new(&line).row(row_of(Y));
    assert!(interior().all(|column| lit[column]));
}

/// `scale`, `dashSize`, `gapSize` and `dashOffset` are uniforms: each reaches
/// the next frame with no `needsUpdate`. The offset starts off zero, because
/// three writes a literal for a zero `dashOffset`.
#[test]
fn the_dash_uniforms_are_live() {
    let mut material = MeshBasicNodeMaterial::line_dashed(Color::from_hex(0xffffff));
    material.dash_size = 4.0;
    material.gap_size = 4.0;
    material.dash_offset = 2.0;
    let line = hairline(material);
    let mut frame = Frame::new(&line);
    assert_pattern(&frame.row(row_of(Y)), 1.0, 2.0, 4.0, 4.0, "first frame");

    let set = |edit: &dyn Fn(&mut MeshBasicNodeMaterial)| {
        edit(line.borrow_mut().payload.material_mut().unwrap());
    };
    set(&|material| material.scale = 2.0);
    assert_pattern(&frame.row(row_of(Y)), 2.0, 2.0, 4.0, 4.0, "scale");
    set(&|material| material.dash_offset = 6.0);
    assert_pattern(&frame.row(row_of(Y)), 2.0, 6.0, 4.0, 4.0, "dashOffset");
    set(&|material| {
        material.dash_size = 6.0;
        material.gap_size = 2.0;
    });
    assert_pattern(
        &frame.row(row_of(Y)),
        2.0,
        6.0,
        6.0,
        2.0,
        "dashSize and gapSize",
    );
}

/// The four nodes replace the four uniforms.
#[test]
fn the_dash_nodes_replace_the_uniforms() {
    use three_rs::nodes::tsl::float;
    let mut material = MeshBasicNodeMaterial::line_dashed(Color::from_hex(0xffffff));
    material.offset_node = Some(float(1.0));
    material.dash_scale_node = Some(float(0.5));
    material.dash_size_node = Some(float(2.0));
    material.gap_size_node = Some(float(3.0));
    let lit = Frame::new(&hairline(material)).row(row_of(Y));
    assert_pattern(&lit, 0.5, 1.0, 2.0, 3.0, "nodes");
}

/// `new Line2NodeMaterial( { dashed: true } )`: the same pattern across the
/// line's whole width, and no round caps past either end.
#[test]
fn a_dashed_fat_line_dashes_its_whole_width_and_has_no_caps() {
    let mut material = MeshBasicNodeMaterial::line2(Color::from_hex(0xffffff));
    material.dashed = true;
    material.dash_size = 4.0;
    material.gap_size = 4.0;
    let mut frame = Frame::new(&fat(material));
    for y in [30.5, 31.5, 32.5, 33.5] {
        let lit = frame.row(row_of(y));
        assert_pattern(&lit, 1.0, 0.0, 4.0, 4.0, "fat dash");
        // The quad starts at the segment's end: a solid fat line's cap would
        // light the two columns before it.
        assert!(lit[START as usize] && !lit[START as usize - 1], "row {y}");
    }
    for y in [28.5, 35.5] {
        assert!(frame.row(row_of(y)).iter().all(|&on| !on), "row {y}");
    }
}

/// The same line solid, for contrast: every column lit, and the caps reach
/// half a line width past each end.
#[test]
fn a_solid_fat_line_keeps_its_caps() {
    let mut material = MeshBasicNodeMaterial::line2(Color::from_hex(0xffffff));
    material.alpha_to_coverage = false;
    let lit = Frame::new(&fat(material)).row(row_of(32.5));
    assert!(interior().all(|column| lit[column]));
    assert!(lit[START as usize - 1], "the start cap");
}

/// A dashed ribbon in world units: one pixel is one world unit here, so the
/// pattern is the screen-space one.
#[test]
fn a_dashed_world_units_line_dashes_too() {
    let mut material = MeshBasicNodeMaterial::line2(Color::from_hex(0xffffff));
    material.dashed = true;
    material.world_units = true;
    material.scale = 0.5;
    let mut frame = Frame::new(&fat(material));
    for y in [31.5, 32.5] {
        assert_pattern(&frame.row(row_of(y)), 0.5, 0.0, 3.0, 1.0, "world units");
    }
}
