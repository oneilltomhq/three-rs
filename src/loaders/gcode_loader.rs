//! Port of `three.js/examples/jsm/loaders/GCodeLoader.js`: the tool path of a
//! 3D print, as line segments that are green where it extrudes and red where
//! it only travels.
//!
//! Read: `G0` / `G1` moves, `G90` / `G91` absolute and relative positioning,
//! `M82` / `M83` absolute and relative extrusion, and `G92`. Anything else is
//! skipped, `G2` / `G3` arcs included, as upstream.
//!
//! The two materials are one instance each upstream; here every
//! `LineSegments` holds its own copy.

use std::path::Path;
use std::rc::Rc;

use super::loader::{decode_text, LoaderSettings};
use super::obj_loader::{is_js_whitespace, parse_float, split_whitespace_runs};
use crate::core::{BufferAttribute, BufferGeometry, ObjectRef};
use crate::error::Error;
use crate::materials::MeshBasicNodeMaterial;
use crate::math::Color;
use crate::objects::{Group, LineSegments};

/// `new GCodeLoader()`.
#[derive(Debug, Clone, Default)]
pub struct GcodeLoader {
    pub(super) settings: LoaderSettings,
    /// `loader.splitLayer`, false by default: an object pair per layer rather
    /// than one for the whole print.
    pub split_layer: bool,
}

/// `state`, less `extruding`: upstream sets it on the state a move leaves, so
/// it only ever holds for that move.
#[derive(Clone, Copy, Default)]
struct State {
    position: [f64; 3],
    e: f64,
    relative: bool,
    /// `extrusionOverride` and `extrusionRelative`: `M82` / `M83`'s say over
    /// `relative`, until the next `G90` / `G91`.
    extrusion_relative: Option<bool>,
}

/// A layer's segments: `vertex` extruded, `pathVertex` travelled.
struct Layer {
    vertex: Vec<f32>,
    path_vertex: Vec<f32>,
    z: f64,
}

impl Layer {
    fn new(z: f64) -> Self {
        Self {
            vertex: Vec::new(),
            path_vertex: Vec::new(),
            z,
        }
    }
}

/// `data.replace( /;.+/g, '' )` on one line of `data.split( '\n' )`. `.` stops
/// at the other line terminators too, so what follows one is not a comment.
fn strip_comments(line: &str) -> String {
    line.split_inclusive(['\r', '\u{2028}', '\u{2029}'])
        .flat_map(|piece| {
            let content = piece.trim_end_matches(['\r', '\u{2028}', '\u{2029}']);
            // `.+` wants a character: a `;` that ends its line stays.
            let code = match content.split_once(';') {
                Some((code, comment)) if !comment.is_empty() => code,
                _ => content,
            };
            [code, &piece[content.len()..]]
        })
        .collect()
}

impl GcodeLoader {
    /// `new GCodeLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.loadAsync( url )`, synchronously.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<ObjectRef, Error> {
        self.settings.load_with(path.as_ref(), |_, bytes| {
            Ok(self.parse(&decode_text(&bytes)))
        })
    }

    /// `loader.parse( data )`, which nothing makes fail: a `Group` named
    /// `gcode`, turned so that the print's z is up.
    pub fn parse(&self, data: &str) -> ObjectRef {
        let mut state = State::default();
        let mut layers: Vec<Layer> = Vec::new();

        for line in data.split('\n') {
            let line = strip_comments(line);
            let tokens = split_whitespace_runs(line.trim_matches(is_js_whitespace));

            // The last of a repeated argument counts.
            let arg = |name: char| {
                tokens[1..]
                    .iter()
                    .rev()
                    .find(|token| token.starts_with([name, name.to_ascii_uppercase()]))
                    .map(|token| parse_float(&token[1..]))
            };

            match tokens[0].to_ascii_uppercase().as_str() {
                // G0/G1 – Linear Movement
                "G0" | "G1" => {
                    let mut next = state;
                    let extrusion_relative = state.extrusion_relative.unwrap_or(state.relative);
                    for (value, name) in next.position.iter_mut().zip(['x', 'y', 'z']) {
                        if let Some(arg) = arg(name) {
                            *value = if state.relative { *value + arg } else { arg };
                        }
                    }
                    if let Some(arg) = arg('e') {
                        next.e = if extrusion_relative {
                            state.e + arg
                        } else {
                            arg
                        };
                    }

                    // Layer change detection is or made by watching Z, it's
                    // made by watching when we extrude at a new Z position
                    let extruding = next.e > state.e;
                    let z = next.position[2];
                    if extruding && layers.last().is_none_or(|layer| z != layer.z) {
                        layers.push(Layer::new(z));
                    }

                    // `addSegment( state, line )`
                    if layers.is_empty() {
                        layers.push(Layer::new(state.position[2]));
                    }
                    let layer = layers.last_mut().expect("a layer was just added");
                    let segments = if extruding {
                        &mut layer.vertex
                    } else {
                        &mut layer.path_vertex
                    };
                    segments.extend(
                        [state, next]
                            .iter()
                            .flat_map(|p| p.position)
                            .map(|v| v as f32),
                    );
                    state = next;
                }
                // G90: Set to Absolute Positioning
                "G90" => {
                    state.relative = false;
                    // reset M82/M83 extrusion override
                    state.extrusion_relative = None;
                }
                // G91: Set to state.relative Positioning
                "G91" => {
                    state.relative = true;
                    state.extrusion_relative = None;
                }
                // M82: Override G91 and put the E axis into absolute mode
                // independent of the other axes
                "M82" => state.extrusion_relative = Some(false),
                // M83: Overrides G90 and put the E axis into relative mode
                // independent of the other axes
                "M83" => state.extrusion_relative = Some(true),
                // G92: Set Position
                "G92" => {
                    for (value, name) in state.position.iter_mut().zip(['x', 'y', 'z']) {
                        *value = arg(name).unwrap_or(*value);
                    }
                    state.e = arg('e').unwrap_or(state.e);
                }
                _ => {}
            }
        }

        let object = Group::new();
        object.borrow_mut().name = "gcode".into();

        let add_object = |vertex: Vec<f32>, extruding: bool, i: usize| {
            let mut geometry = BufferGeometry::new();
            geometry.set_attribute("position", BufferAttribute::new(vertex, 3));
            let mut material = MeshBasicNodeMaterial::line(Color::from_hex(if extruding {
                0x00ff00
            } else {
                0xff0000
            }));
            material.name = if extruding { "extruded" } else { "path" };
            let segments = LineSegments::new(Rc::new(geometry), material);
            segments.borrow_mut().name = format!("layer{i}");
            object.add(&segments);
        };

        if self.split_layer {
            for (i, layer) in layers.into_iter().enumerate() {
                add_object(layer.vertex, true, i);
                add_object(layer.path_vertex, false, i);
            }
        } else {
            let count = layers.len();
            let mut vertex = Vec::new();
            let mut path_vertex = Vec::new();
            for mut layer in layers {
                vertex.append(&mut layer.vertex);
                path_vertex.append(&mut layer.path_vertex);
            }
            add_object(vertex, true, count);
            add_object(path_vertex, false, count);
        }

        object
            .borrow_mut()
            .rotation
            .set(-std::f64::consts::FRAC_PI_2, 0.0, 0.0);
        object
    }
}
