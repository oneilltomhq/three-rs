//! Port of `three.js/examples/jsm/loaders/PLYLoader.js` — the Stanford
//! polygon format, ASCII and binary of either endianness.
//!
//! Ported: `parse()` whole. The header (`format`, `element`, `property` and
//! list properties, any of `\n`, `\r` and `\r\n` ending its lines), every
//! scalar type under both of its names, the property-name aliases for
//! position, normal, uv and colour, per-vertex colours, faces of three or
//! four vertices (a quad splits into `0,1,2` and `0,2,3`; any other count is
//! dropped), per-face `texcoord` lists and per-face colours (either makes the
//! geometry non-indexed), `setPropertyNameMapping` and
//! `setCustomPropertyNameMapping`. Upstream's behaviour is kept where it shows:
//!
//! - an attribute's array has the type its first property had in the file, so
//!   a file of `short` positions gives an `Int16` attribute, not normalized;
//! - colours are read as sRGB, converted to the working space and rounded back
//!   to the file's type, normalized unless that type is a float;
//! - an ASCII body that ends early keeps the elements read so far, while a
//!   binary one is an error, as `DataView`'s `RangeError` is;
//! - a property the mapping names but the file lacks is NaN in a float
//!   attribute and 0 in an integer one, as a typed array stores `undefined`.
//!
//! Divergences:
//!
//! - a `double` property makes a `Float32` attribute: the port has no
//!   `Float64` array, and neither does a WebGPU vertex buffer;
//! - a face index past the last vertex is an error when per-face data makes the
//!   geometry non-indexed, where three expands it to `undefined`; an indexed
//!   geometry keeps the index, as in three;
//! - `computeBoundingSphere()` is not called, because the port computes the
//!   sphere when something asks for it.
//!
//! Not ported: the header's comments and `obj_info`, which three parses and
//! drops; `console.log` of an unknown header line, which is skipped silently;
//! `Loader`'s `manager`, `path`, `requestHeader` and `withCredentials`, and
//! the callback-style `load()` — this one is synchronous.
//!
//! `tests/loaders_ply.rs` checks it against three's own loader, over the PLY
//! models in three's tree and over inputs for the rules above.

use std::collections::HashMap;
use std::path::Path;

use super::loader::LoaderSettings;
use super::obj_loader::{is_js_whitespace, parse_float, parse_int, split_whitespace_runs};
use crate::core::{ArrayKind, BufferAttribute, BufferGeometry, TypedArray};
use crate::error::Error;
use crate::math::{Color, ColorSpace};

/// `new PLYLoader()`.
#[derive(Debug, Clone, Default)]
pub struct PlyLoader {
    pub(super) settings: LoaderSettings,
    property_name_mapping: HashMap<String, String>,
    /// In insertion order, as `Object.keys()` gives it.
    custom_property_mapping: Vec<(String, Vec<String>)>,
}

/// A scalar type of the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scalar {
    Int8,
    Uint8,
    Int16,
    Uint16,
    Int32,
    Uint32,
    Float32,
    Float64,
}

impl Scalar {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "int8" | "char" => Self::Int8,
            "uint8" | "uchar" => Self::Uint8,
            "int16" | "short" => Self::Int16,
            "uint16" | "ushort" => Self::Uint16,
            "int32" | "int" => Self::Int32,
            "uint32" | "uint" => Self::Uint32,
            "float32" | "float" => Self::Float32,
            "float64" | "double" => Self::Float64,
            _ => return None,
        })
    }

    /// `isFloatType( type )`.
    fn is_float(self) -> bool {
        matches!(self, Self::Float32 | Self::Float64)
    }

    /// `getBufferAttributeClass( type )`.
    fn array_kind(self) -> ArrayKind {
        match self {
            Self::Int8 => ArrayKind::I8,
            Self::Uint8 => ArrayKind::U8,
            Self::Int16 => ArrayKind::I16,
            Self::Uint16 => ArrayKind::U16,
            Self::Int32 => ArrayKind::I32,
            Self::Uint32 => ArrayKind::U32,
            Self::Float32 | Self::Float64 => ArrayKind::F32,
        }
    }

    /// `getColorScale( type )`.
    fn color_scale(self) -> f64 {
        match self {
            Self::Uint16 => 1.0 / 65535.0,
            Self::Float32 | Self::Float64 => 1.0,
            _ => 1.0 / 255.0,
        }
    }

    /// `parseASCIINumber( n, type )`.
    fn parse(self, token: &str) -> f64 {
        if self.is_float() {
            parse_float(token)
        } else {
            parse_int(token)
        }
    }

    /// `getBinaryReader( dataview, type, little_endian )`: the value at `*at`,
    /// which moves past it.
    fn read(self, body: &[u8], at: &mut usize, little_endian: bool) -> Result<f64, Error> {
        fn bytes<const N: usize>(
            body: &[u8],
            at: &mut usize,
            little_endian: bool,
        ) -> Result<[u8; N], Error> {
            let mut word: [u8; N] = body
                .get(*at..*at + N)
                .and_then(|slice| slice.try_into().ok())
                .ok_or_else(|| {
                    malformed(
                        "body",
                        format!("ends inside a value at byte {at}", at = *at),
                    )
                })?;
            *at += N;
            // Assembled little-endian below, whatever this machine is.
            if !little_endian {
                word.reverse();
            }
            Ok(word)
        }
        Ok(match self {
            Self::Int8 => f64::from(i8::from_le_bytes(bytes(body, at, little_endian)?)),
            Self::Uint8 => f64::from(u8::from_le_bytes(bytes(body, at, little_endian)?)),
            Self::Int16 => f64::from(i16::from_le_bytes(bytes(body, at, little_endian)?)),
            Self::Uint16 => f64::from(u16::from_le_bytes(bytes(body, at, little_endian)?)),
            Self::Int32 => f64::from(i32::from_le_bytes(bytes(body, at, little_endian)?)),
            Self::Uint32 => f64::from(u32::from_le_bytes(bytes(body, at, little_endian)?)),
            Self::Float32 => f64::from(f32::from_le_bytes(bytes(body, at, little_endian)?)),
            Self::Float64 => f64::from_le_bytes(bytes(body, at, little_endian)?),
        })
    }
}

/// A PLY file three's loader would throw on.
fn malformed(what: &'static str, value: String) -> Error {
    Error::UnsupportedFormat {
        what: match what {
            "body" => "PLY body",
            "header" => "PLY header",
            "type" => "PLY property type",
            _ => "PLY face",
        },
        value,
    }
}

/// `make_ply_element_property()`'s `property`.
struct Property {
    name: String,
    /// `property.type`, or a list's `itemType`.
    value: Scalar,
    /// A list's `countType`.
    count: Option<Scalar>,
}

/// One `element` block of the header.
struct ElementDesc {
    name: String,
    count: f64,
    properties: Vec<Property>,
}

struct Header {
    format: String,
    elements: Vec<ElementDesc>,
}

/// One element's values, in the order of its properties.
enum Value {
    Number(f64),
    List(Vec<f64>),
}

/// Where an attribute's components are among an element's properties.
struct Components {
    indices: Vec<Option<usize>>,
    scalar: Scalar,
    usage: bool,
}

/// `getAttributeDescriptor( properties )`.
struct Descriptor {
    position: Components,
    normal: Components,
    uv: Components,
    color: Components,
    custom: Vec<Components>,
    texcoord: Option<(usize, Scalar)>,
    /// `element.vertex_indices || element.vertex_index`.
    vertex_indices: Option<usize>,
}

/// The property an element's field of this name comes from. Two properties
/// of one name write the same field, so the later one wins.
fn field(properties: &[Property], name: &str) -> Option<usize> {
    properties.iter().rposition(|p| p.name == name)
}

/// The descriptor of a predefined attribute, each component known by the
/// first of its aliases that is there. The type is the first component's.
fn components(properties: &[Property], aliases: &[&[&str]], default: Scalar) -> Components {
    let found: Vec<Option<&Property>> = aliases
        .iter()
        .map(|names| {
            names
                .iter()
                .find_map(|name| properties.iter().find(|p| p.name == *name))
        })
        .collect();
    Components {
        indices: found
            .iter()
            .map(|p| p.and_then(|p| field(properties, &p.name)))
            .collect(),
        scalar: found[0].map_or(default, |p| p.value),
        usage: found.iter().all(Option::is_some),
    }
}

/// `createBuffer()`'s arrays.
#[derive(Default)]
struct Buffer {
    indices: Vec<u32>,
    vertices: Vec<f64>,
    normals: Vec<f64>,
    uvs: Vec<f64>,
    face_vertex_uvs: Vec<f64>,
    colors: Vec<f64>,
    face_vertex_colors: Vec<f64>,
    custom: Vec<Vec<f64>>,
    vertex: Option<Descriptor>,
    face: Option<Descriptor>,
}

/// `Math.round( x )`.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

impl Components {
    /// `element[ names[ i ] ]`, each in turn; `undefined`, NaN here, where the
    /// file has no such property.
    fn values<'a>(&'a self, element: &'a [Value]) -> impl Iterator<Item = f64> + 'a {
        self.indices
            .iter()
            .map(|index| match index.map(|i| &element[i]) {
                Some(Value::Number(value)) => *value,
                _ => f64::NAN,
            })
    }

    /// The element's sRGB colour in the working space, in the file's type.
    fn color(&self, element: &[Value]) -> [f64; 3] {
        let scale = self.scalar.color_scale();
        let mut scaled = self.values(element).map(|value| value * scale);
        let mut next = || scaled.next().unwrap_or(f64::NAN);
        let mut color = Color::default();
        // convert to float for color space conversion
        color.set_rgb(next(), next(), next(), ColorSpace::Srgb);
        // convert back to original type
        let inv_scale = 1.0 / scale;
        [color.r, color.g, color.b].map(|c| {
            if self.scalar.is_float() {
                c
            } else {
                js_round(c * inv_scale)
            }
        })
    }

    fn attribute(&self, values: &[f64], item_size: usize, normalized: bool) -> BufferAttribute {
        BufferAttribute::from_typed(
            TypedArray::from_f64(self.scalar.array_kind(), values),
            item_size,
            normalized,
        )
    }

    fn color_attribute(&self, values: &[f64]) -> BufferAttribute {
        self.attribute(values, 3, !self.scalar.is_float())
    }
}

impl PlyLoader {
    /// `new PLYLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.setPropertyNameMapping( mapping )`: names in the file, and the
    /// default property each one stands for, e.g. `( "diffuse_red", "red" )`.
    pub fn set_property_name_mapping<K: Into<String>, V: Into<String>>(
        &mut self,
        mapping: impl IntoIterator<Item = (K, V)>,
    ) {
        self.property_name_mapping = mapping
            .into_iter()
            .map(|(from, to)| (from.into(), to.into()))
            .collect();
    }

    /// `loader.setCustomPropertyNameMapping( mapping )`: an attribute to make
    /// and the vertex properties that are its components, whose number is its
    /// item size.
    pub fn set_custom_property_name_mapping<K: Into<String>, V: Into<String>>(
        &mut self,
        mapping: impl IntoIterator<Item = (K, Vec<V>)>,
    ) {
        self.custom_property_mapping = mapping
            .into_iter()
            .map(|(name, properties)| {
                (
                    name.into(),
                    properties.into_iter().map(Into::into).collect(),
                )
            })
            .collect();
    }

    /// `loader.loadAsync( url )`, synchronously.
    pub fn load<P: AsRef<Path>>(&self, path: P) -> Result<BufferGeometry, Error> {
        self.settings
            .load_with(path.as_ref(), |_, bytes| self.parse(&bytes))
    }

    /// `loader.parse( arrayBuffer )`.
    pub fn parse(&self, data: &[u8]) -> Result<BufferGeometry, Error> {
        let (header_text, header_length) = extract_header_text(data);
        let header = self.parse_header(&header_text)?;
        if header.format == "ascii" {
            self.parse_ascii(&String::from_utf8_lossy(data), &header)
        } else {
            self.parse_binary(data, header_length, &header)
        }
    }

    /// `loader.parse( string )`: an ASCII file already decoded.
    pub fn parse_text(&self, data: &str) -> Result<BufferGeometry, Error> {
        let header = self.parse_header(data)?;
        self.parse_ascii(data, &header)
    }

    fn parse_header(&self, data: &str) -> Result<Header, Error> {
        let mut header = Header {
            format: String::new(),
            elements: Vec::new(),
        };

        // `/^ply([\s\S]*)end_header(\r\n|\r|\n)/`, greedy: the last one that a
        // line end follows.
        const END: &str = "end_header";
        let Some(text) = data.strip_prefix("ply").and_then(|rest| {
            rest.rmatch_indices(END)
                .find(|(at, _)| rest[at + END.len()..].starts_with(['\r', '\n']))
                .map(|(at, _)| &rest[..at])
        }) else {
            return Ok(header);
        };

        for line in text.split(['\r', '\n']) {
            let line = line.trim_matches(is_js_whitespace);
            if line.is_empty() {
                continue;
            }
            let values = split_whitespace_runs(line);
            let value = |i: usize| values.get(i).copied().unwrap_or_default();
            match values[0] {
                "format" => header.format = value(1).to_string(),
                "element" => header.elements.push(ElementDesc {
                    name: value(1).to_string(),
                    count: parse_int(value(2)),
                    properties: Vec::new(),
                }),
                "property" => {
                    let element = header.elements.last_mut().ok_or_else(|| {
                        malformed("header", format!("'{line}' before any element"))
                    })?;
                    let scalar = |name: &str| {
                        Scalar::from_name(name)
                            .ok_or_else(|| malformed("type", format!("'{name}' in '{line}'")))
                    };
                    let (count, item, name) = if value(1) == "list" {
                        (Some(scalar(value(2))?), value(3), value(4))
                    } else {
                        (None, value(1), value(2))
                    };
                    element.properties.push(Property {
                        name: self
                            .property_name_mapping
                            .get(name)
                            .map_or(name, String::as_str)
                            .to_string(),
                        value: scalar(item)?,
                        count,
                    });
                }
                // `comment` and `obj_info`, which nothing reads, and lines
                // three logs as unhandled.
                _ => {}
            }
        }

        Ok(header)
    }

    fn descriptor(&self, properties: &[Property]) -> Descriptor {
        let float = Scalar::Float32;
        Descriptor {
            position: components(
                properties,
                &[
                    &["x", "px", "posx"],
                    &["y", "py", "posy"],
                    &["z", "pz", "posz"],
                ],
                float,
            ),
            normal: components(
                properties,
                &[&["nx", "normalx"], &["ny", "normaly"], &["nz", "normalz"]],
                float,
            ),
            uv: components(
                properties,
                &[
                    &["s", "u", "texture_u", "tx"],
                    &["t", "v", "texture_v", "ty"],
                ],
                float,
            ),
            color: components(
                properties,
                &[
                    &["red", "diffuse_red", "r", "diffuse_r"],
                    &["green", "diffuse_green", "g", "diffuse_g"],
                    &["blue", "diffuse_blue", "b", "diffuse_b"],
                ],
                Scalar::Uint8,
            ),
            custom: self
                .custom_property_mapping
                .iter()
                .map(|(_, names)| {
                    // The properties' own type when they share one.
                    let mut types = names
                        .iter()
                        .filter_map(|name| properties.iter().find(|p| p.name == *name))
                        .map(|p| p.value);
                    let scalar = match types.next() {
                        Some(first) if types.all(|t| t == first) => first,
                        _ => float,
                    };
                    let indices: Vec<_> =
                        names.iter().map(|name| field(properties, name)).collect();
                    Components {
                        usage: indices.iter().all(Option::is_some),
                        indices,
                        scalar,
                    }
                })
                .collect(),
            texcoord: field(properties, "texcoord").map(|i| (i, properties[i].value)),
            vertex_indices: field(properties, "vertex_indices")
                .or_else(|| field(properties, "vertex_index")),
        }
    }

    fn parse_ascii(&self, data: &str, header: &Header) -> Result<BufferGeometry, Error> {
        // `/end_header\s+(\S[\s\S]*\S|\S)\s*$/`: from the first `end_header`
        // that whitespace and then anything else follow.
        const END: &str = "end_header";
        let body = data
            .match_indices(END)
            .map(|(at, _)| &data[at + END.len()..])
            .find(|rest| {
                rest.starts_with(is_js_whitespace)
                    && !rest.trim_matches(is_js_whitespace).is_empty()
            })
            .unwrap_or_default();
        let mut tokens = body.split(is_js_whitespace).filter(|t| !t.is_empty());

        self.read_elements(header, |properties| {
            let mut element = Vec::with_capacity(properties.len());
            for property in properties {
                let Some(token) = tokens.next() else {
                    return Ok(None);
                };
                element.push(match property.count {
                    None => Value::Number(property.value.parse(token)),
                    Some(count) => {
                        let n = count.parse(token);
                        let mut list = Vec::new();
                        while (list.len() as f64) < n {
                            let Some(token) = tokens.next() else {
                                return Ok(None);
                            };
                            list.push(property.value.parse(token));
                        }
                        Value::List(list)
                    }
                });
            }
            Ok(Some(element))
        })
    }

    fn parse_binary(
        &self,
        data: &[u8],
        header_length: usize,
        header: &Header,
    ) -> Result<BufferGeometry, Error> {
        let little_endian = header.format == "binary_little_endian";
        let body = data
            .get(header_length..)
            .ok_or_else(|| malformed("body", "starts past the end of the file".into()))?;
        let mut at = 0;

        self.read_elements(header, |properties| {
            let mut element = Vec::with_capacity(properties.len());
            for property in properties {
                element.push(match property.count {
                    None => Value::Number(property.value.read(body, &mut at, little_endian)?),
                    Some(count) => {
                        let n = count.read(body, &mut at, little_endian)?;
                        let mut list = Vec::new();
                        while (list.len() as f64) < n {
                            list.push(property.value.read(body, &mut at, little_endian)?);
                        }
                        Value::List(list)
                    }
                });
            }
            Ok(Some(element))
        })
    }

    /// The loop `parseASCII()` and `parseBinary()` share: every element of
    /// every block through `handleElement()`, until `read` has no more.
    fn read_elements(
        &self,
        header: &Header,
        mut read: impl FnMut(&[Property]) -> Result<Option<Vec<Value>>, Error>,
    ) -> Result<BufferGeometry, Error> {
        let mut buffer = Buffer {
            custom: vec![Vec::new(); self.custom_property_mapping.len()],
            ..Buffer::default()
        };
        let mut ended = false;
        for element_desc in &header.elements {
            let descriptor = self.descriptor(&element_desc.properties);
            let mut j = 0.0;
            while j < element_desc.count {
                let Some(element) = read(&element_desc.properties)? else {
                    ended = true;
                    break;
                };
                match element_desc.name.as_str() {
                    "vertex" => handle_vertex(&mut buffer, &element, &descriptor),
                    "face" => handle_face(&mut buffer, &element, &descriptor)?,
                    _ => {}
                }
                j += 1.0;
            }
            match element_desc.name.as_str() {
                "vertex" => buffer.vertex = Some(descriptor),
                "face" => buffer.face = Some(descriptor),
                _ => {}
            }
            if ended {
                break;
            }
        }
        self.post_process(&buffer)
    }

    fn post_process(&self, buffer: &Buffer) -> Result<BufferGeometry, Error> {
        let mut geometry = BufferGeometry::new();

        // mandatory buffer data
        if !buffer.indices.is_empty() {
            geometry.set_index(&buffer.indices);
        }

        let Some(vertex) = &buffer.vertex else {
            geometry.set_attribute("position", BufferAttribute::new(Vec::new(), 3));
            return Ok(geometry);
        };
        geometry.set_attribute(
            "position",
            vertex.position.attribute(&buffer.vertices, 3, false),
        );

        // optional buffer data
        if !buffer.normals.is_empty() {
            geometry.set_attribute("normal", vertex.normal.attribute(&buffer.normals, 3, false));
        }
        if !buffer.uvs.is_empty() {
            geometry.set_attribute("uv", vertex.uv.attribute(&buffer.uvs, 2, false));
        }
        if !buffer.colors.is_empty() {
            geometry.set_attribute("color", vertex.color.color_attribute(&buffer.colors));
        }

        // custom buffer data
        for (((name, properties), values), components) in self
            .custom_property_mapping
            .iter()
            .zip(&buffer.custom)
            .zip(&vertex.custom)
        {
            if !values.is_empty() {
                geometry.set_attribute(name, components.attribute(values, properties.len(), false));
            }
        }

        if !buffer.face_vertex_uvs.is_empty() || !buffer.face_vertex_colors.is_empty() {
            let vertices = buffer.vertices.len() / 3;
            if let Some(index) = buffer.indices.iter().find(|&&i| i as usize >= vertices) {
                return Err(malformed(
                    "face",
                    format!("names vertex {index} of {vertices}"),
                ));
            }
            geometry = geometry.to_non_indexed();

            if let Some(face) = &buffer.face {
                if let Some((_, scalar)) =
                    face.texcoord.filter(|_| !buffer.face_vertex_uvs.is_empty())
                {
                    let array = TypedArray::from_f64(scalar.array_kind(), &buffer.face_vertex_uvs);
                    geometry.set_attribute("uv", BufferAttribute::from_typed(array, 2, false));
                }
                if !buffer.face_vertex_colors.is_empty() {
                    geometry.set_attribute(
                        "color",
                        face.color.color_attribute(&buffer.face_vertex_colors),
                    );
                }
            }
        }

        Ok(geometry)
    }
}

/// `handleElement()` for a `vertex`.
fn handle_vertex(buffer: &mut Buffer, element: &[Value], descriptor: &Descriptor) {
    let Descriptor {
        position,
        normal,
        uv,
        color,
        custom,
        ..
    } = descriptor;
    if position.usage {
        buffer.vertices.extend(position.values(element));
    }
    if normal.usage {
        buffer.normals.extend(normal.values(element));
    }
    if uv.usage {
        buffer.uvs.extend(uv.values(element));
    }
    if color.usage {
        buffer.colors.extend(color.color(element));
    }
    for (values, components) in buffer.custom.iter_mut().zip(custom) {
        values.extend(components.values(element));
    }
}

/// `handleElement()` for a `face`.
fn handle_face(
    buffer: &mut Buffer,
    element: &[Value],
    descriptor: &Descriptor,
) -> Result<(), Error> {
    let list = |index: Option<usize>| match index.map(|i| &element[i]) {
        Some(Value::List(list)) => Some(list.as_slice()),
        _ => None,
    };
    let vertex_indices = list(descriptor.vertex_indices)
        .ok_or_else(|| malformed("face", "has no vertex_indices list".into()))?;
    let texcoord = list(descriptor.texcoord.map(|(i, _)| i)).unwrap_or_default();

    // according to the spec, quads need to be split along a specific rule
    // 4 0 1 2 3 results in 0,1,2 and 0,2,3
    let corners: &[usize] = match vertex_indices.len() {
        3 => &[0, 1, 2],
        4 => &[0, 1, 2, 0, 2, 3],
        _ => &[],
    };
    buffer
        .indices
        .extend(corners.iter().map(|&i| vertex_indices[i] as i64 as u32));
    if texcoord.len() == vertex_indices.len() * 2 {
        for &i in corners {
            buffer
                .face_vertex_uvs
                .extend([texcoord[i * 2], texcoord[i * 2 + 1]]);
        }
    }

    // face colors
    if descriptor.color.usage {
        let color = descriptor.color.color(element);
        // Three corners whatever the face, and three more for a quad.
        let corners = if vertex_indices.len() == 4 { 6 } else { 3 };
        for _ in 0..corners {
            buffer.face_vertex_colors.extend(color);
        }
    }
    Ok(())
}

/// `extractHeaderText( bytes )`: the header's lines joined by `\r`, and the
/// length of the header in the file.
fn extract_header_text(bytes: &[u8]) -> (String, usize) {
    let has_crnl = bytes.starts_with(b"ply\r\n");
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut i = 0;
    while i < bytes.len() {
        // `String.fromCharCode( byte )`.
        let c = char::from(bytes[i]);
        i += 1;
        if c != '\n' && c != '\r' {
            line.push(c);
            continue;
        }
        let end = line == "end_header";
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        if end {
            break;
        }
    }
    // ascii section using \r\n as line endings
    if has_crnl {
        i += 1;
    }
    (lines.join("\r") + "\r", i)
}
