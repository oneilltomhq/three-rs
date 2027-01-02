//! Port of `three.js/examples/jsm/loaders/STLLoader.js`: STL meshes, ASCII and
//! binary.
//!
//! As upstream, the geometry is never indexed and each face's normal is on its
//! three vertices; an ASCII file may hold several solids, one geometry group
//! each; and a binary file whose header has a `COLOR=` default is coloured per
//! face. Not ported is the `console.error` for an ASCII face without exactly
//! one normal and three vertices: the face is kept as it is, as three keeps
//! it.
//!
//! The ASCII grammar is three's regular expressions, written out: whatever
//! they skip is skipped here.

use std::path::Path;

use super::loader::LoaderSettings;
use super::obj_loader::{is_js_whitespace, parse_float};
use crate::core::{BufferAttribute, BufferGeometry};
use crate::error::Error;
use crate::math::{Color, ColorSpace};

/// `STLLoader.parse()`'s return value: the geometry and what three hangs on
/// it.
#[derive(Debug, Clone)]
pub struct Stl {
    /// `position` and `normal`, and `color` in a coloured binary file.
    pub geometry: BufferGeometry,
    /// `geometry.userData.groupNames`: an ASCII file's solids, one for each of
    /// the geometry's groups. Empty for a binary file.
    pub group_names: Vec<String>,
    /// `geometry.alpha`: the opacity a coloured binary file gives the whole
    /// mesh, for the material's `opacity`. `None` is `geometry.hasColors`
    /// unset.
    pub alpha: Option<f64>,
}

/// `new STLLoader()`.
#[derive(Debug, Clone, Default)]
pub struct StlLoader {
    pub(super) settings: LoaderSettings,
}

/// The bytes before the first face: an 80-byte header and the face count.
const DATA_OFFSET: usize = 84;
/// A normal, three vertices and a 16-bit attribute.
const FACE_LENGTH: usize = 12 * 4 + 2;

fn f32_at(data: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(data[offset..offset + 4].try_into().expect("four bytes"))
}

impl StlLoader {
    /// `new STLLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.loadAsync( url )`, synchronously.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<Stl, Error> {
        self.settings
            .load_with(path.as_ref(), |_, bytes| self.parse(&bytes))
    }

    /// `loader.parse( data )`. A file too short to hold a binary header is an
    /// error even when it is ASCII, as it is upstream.
    pub fn parse(&self, data: &[u8]) -> Result<Stl, Error> {
        if data.len() < DATA_OFFSET {
            return Err(error("the file is shorter than an STL header"));
        }
        if is_binary(data) {
            parse_binary(data)
        } else {
            Ok(parse_ascii(&String::from_utf8_lossy(data)))
        }
    }
}

fn error(reason: impl Into<String>) -> Error {
    Error::Parse {
        loader: "STLLoader",
        reason: reason.into(),
    }
}

fn face_count(data: &[u8]) -> usize {
    u32::from_le_bytes(data[80..84].try_into().expect("four bytes")) as usize
}

/// `isBinary( data )`.
fn is_binary(data: &[u8]) -> bool {
    if (DATA_OFFSET as u64) + face_count(data) as u64 * FACE_LENGTH as u64 == data.len() as u64 {
        return true;
    }

    // An ASCII STL data must begin with 'solid ' as the first six bytes.
    // However, ASCII STLs lacking the SPACE after the 'd' are known to be
    // plentiful. So, check the first 5 bytes for 'solid'.

    // Several encodings, such as UTF-8, precede the text with up to 5 bytes.
    // Search for "solid" to start anywhere after those prefixes.
    !(0..5).any(|offset| data[offset..].starts_with(b"solid"))
}

fn parse_binary(data: &[u8]) -> Result<Stl, Error> {
    let faces = face_count(data);

    // process STL header
    // check for default color in header ("COLOR=rgba" sequence).
    let default_color = data[..80]
        .windows(10)
        .rfind(|window| window.starts_with(b"COLOR="))
        .map(|window| [6, 7, 8, 9].map(|i| f64::from(window[i]) / 255.0));

    // The last face's attribute is only read for its colour.
    let slack = if default_color.is_some() { 0 } else { 2 };
    if faces > 0 && (data.len() - DATA_OFFSET + slack) / FACE_LENGTH < faces {
        return Err(error(format!("the file ends before its {faces} faces do")));
    }

    let mut vertices = Vec::with_capacity(faces * 9);
    let mut normals = Vec::with_capacity(faces * 9);
    let mut colors = Vec::new();

    for face in 0..faces {
        let start = DATA_OFFSET + face * FACE_LENGTH;
        let normal = [0, 4, 8].map(|offset| f32_at(data, start + offset));
        vertices.extend((3..12).map(|i| f32_at(data, start + i * 4)));
        for _ in 0..3 {
            normals.extend(normal);
        }

        if let Some([r, g, b, _]) = default_color {
            let packed = u16::from_le_bytes([data[start + 48], data[start + 49]]);
            let [r, g, b] = if packed & 0x8000 == 0 {
                // facet has its own unique color
                [0, 5, 10].map(|shift| f64::from((packed >> shift) & 0x1f) / 31.0)
            } else {
                [r, g, b]
            };
            let mut color = Color::default();
            color.set_rgb(r, g, b, ColorSpace::Srgb);
            for _ in 0..3 {
                colors.extend([color.r, color.g, color.b].map(|c| c as f32));
            }
        }
    }

    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", BufferAttribute::new(vertices, 3));
    geometry.set_attribute("normal", BufferAttribute::new(normals, 3));
    if default_color.is_some() {
        geometry.set_attribute("color", BufferAttribute::new(colors, 3));
    }
    Ok(Stl {
        geometry,
        group_names: Vec::new(),
        alpha: default_color.map(|[.., alpha]| alpha),
    })
}

fn parse_ascii(data: &str) -> Stl {
    let mut geometry = BufferGeometry::new();
    let mut vertices: Vec<f32> = Vec::new();
    let mut normals: Vec<f32> = Vec::new();
    let mut group_names = Vec::new();
    // Declared outside the loops upstream, so a face without a normal has the
    // one before it.
    let mut normal = [0.0; 3];

    for (group, solid) in blocks(data, "solid", "endsolid").enumerate() {
        let start_vertex = vertices.len() / 3;
        group_names.push(solid_name(solid).to_string());

        for face in blocks(solid, "facet", "endfacet") {
            if let Some(last) = float_triples(face, "normal").last() {
                normal = last;
            }
            for vertex in float_triples(face, "vertex") {
                vertices.extend(vertex);
                normals.extend(normal);
            }
        }

        let count = vertices.len() / 3 - start_vertex;
        geometry.add_group(start_vertex, count, group);
    }

    geometry.set_attribute("position", BufferAttribute::new(vertices, 3));
    geometry.set_attribute("normal", BufferAttribute::new(normals, 3));
    Stl {
        geometry,
        group_names,
        alpha: None,
    }
}

/// The matches of `/open([\s\S]*?)close/g`.
fn blocks<'a>(
    text: &'a str,
    open: &'static str,
    close: &'static str,
) -> impl Iterator<Item = &'a str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let block = &rest[rest.find(open)?..];
        let end = open.len() + block[open.len()..].find(close)? + close.len();
        rest = &block[end..];
        Some(&block[..end])
    })
}

/// `/solid\s(.+)/`, or an empty name.
fn solid_name(solid: &str) -> &str {
    solid
        .match_indices("solid")
        .filter_map(|(at, word)| solid[at + word.len()..].strip_prefix(is_js_whitespace))
        .filter_map(|rest| rest.split(['\n', '\r', '\u{2028}', '\u{2029}']).next())
        .find(|name| !name.is_empty())
        .unwrap_or("")
}

/// The matches of `keyword` and three `patternFloat`s, each
/// `/[\s]+([+-]?(?:\d*)(?:\.\d*)?(?:[eE][+-]?\d+)?)/`.
fn float_triples<'a>(text: &'a str, keyword: &'static str) -> impl Iterator<Item = [f32; 3]> + 'a {
    let mut rest = text;
    std::iter::from_fn(move || loop {
        rest = &rest[rest.find(keyword)? + keyword.len()..];
        let mut values = [""; 3];
        if let Some(after) = match_floats(rest, &mut values) {
            rest = after;
            return Some(values.map(|value| parse_float(value) as f32));
        }
    })
}

/// Fills `values` from `text` and returns what is left. A float may be empty,
/// so a run of whitespace that ends in something else can still stand for
/// several of them: the shorter matches of `[\s]+` are tried as well.
fn match_floats<'a>(text: &'a str, values: &mut [&'a str]) -> Option<&'a str> {
    let Some((value, others)) = values.split_first_mut() else {
        return Some(text);
    };
    let after_space = text.trim_start_matches(is_js_whitespace);
    let run = &text[..text.len() - after_space.len()];
    if run.is_empty() {
        return None;
    }

    let (float, after) = after_space.split_at(float_length(after_space));
    *value = float;
    if let Some(after) = match_floats(after, others) {
        return Some(after);
    }

    *value = "";
    run.char_indices()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .find_map(|(shorter, _)| match_floats(&text[shorter..], others))
}

/// The length of `[+-]?\d*(\.\d*)?([eE][+-]?\d+)?` at the start of `text`.
fn float_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        bytes[from..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let sign = |at: usize| usize::from(matches!(bytes.get(at), Some(b'+' | b'-')));

    let mut end = sign(0);
    end += digits(end);
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        end += digits(end);
    }
    if let Some(b'e' | b'E') = bytes.get(end) {
        let exponent = end + 1 + sign(end + 1);
        let count = digits(exponent);
        if count > 0 {
            end = exponent + count;
        }
    }
    end
}
