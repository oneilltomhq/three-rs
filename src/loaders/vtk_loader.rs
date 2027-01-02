//! Port of `three.js/examples/jsm/loaders/VTKLoader.js`: VTK `POLYDATA`, as
//! a legacy file (ASCII or binary) or as XML (`.vtp`), with its data as text,
//! base64 or zlib in base64, inline or appended.
//!
//! What is read is upstream's: points, polygons, triangle strips, normals, and
//! in a legacy ASCII file colours per point or per cell. So are the quirks,
//! and these change what is drawn:
//!
//! * a legacy ASCII file of points alone comes out with none, because one with
//!   as many colours as indices is taken for a file coloured per cell;
//! * cell colours go through the sRGB conversion twice;
//! * in a legacy binary file, whatever array comes first under `POINT_DATA` is
//!   read as normals;
//! * of several strips in an XML file, each takes its vertices from the start
//!   of the first.
//!
//! Where the port differs:
//!
//! * a file under 250 bytes loads, and so does a legacy binary file of points
//!   alone, where upstream throws;
//! * an XML file of several `Piece`s is an error, where upstream makes an
//!   empty geometry;
//! * so is an index past the last point, which upstream leaves for the GPU.

use std::path::Path;

use roxmltree::Node;

use super::loader::{decode_text, LoaderSettings};
use super::obj_loader::{is_js_whitespace, parse_float, parse_int, split_whitespace_runs};
use super::pcd_loader::to_int32;
use crate::core::{BufferAttribute, BufferGeometry, Index};
use crate::error::Error;
use crate::math::{Color, ColorSpace};

/// `new VTKLoader()`.
#[derive(Debug, Clone, Default)]
pub struct VtkLoader {
    pub(super) settings: LoaderSettings,
}

fn error(reason: impl Into<String>) -> Error {
    Error::Parse {
        loader: "VTKLoader",
        reason: reason.into(),
    }
}

impl VtkLoader {
    /// `new VTKLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.loadAsync( url )`, synchronously.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<BufferGeometry, Error> {
        self.settings
            .load_with(path.as_ref(), |_, bytes| self.parse(&bytes))
    }

    /// `loader.parse( data )`.
    pub fn parse(&self, data: &[u8]) -> Result<BufferGeometry, Error> {
        // get the 5 first lines of the files to check if there is the key word
        // binary
        let meta = decode_text(&data[..data.len().min(250)]);
        let mut meta = meta.split('\n');
        if meta.next().is_some_and(|line| line.contains("xml")) {
            return parse_xml(&decode_text(data));
        }
        match meta.nth(1) {
            Some(line) if line.contains("ASCII") => parse_ascii(&decode_text(data)),
            Some(_) => parse_binary(data),
            None => Err(error("the header is shorter than three lines")),
        }
    }
}

/// The `DATASET` line's check.
fn check_dataset(line: &str) -> Result<(), Error> {
    match line.split(' ').nth(1) {
        Some("POLYDATA") => Ok(()),
        dataset => Err(error(format!(
            "Unsupported DATASET type: {}",
            dataset.unwrap_or("undefined")
        ))),
    }
}

fn float_attribute(values: Vec<f32>) -> BufferAttribute {
    BufferAttribute::new(values, 3)
}

// ---------------------------------------------------------------------------
// Legacy, ASCII
// ---------------------------------------------------------------------------

/// Which list a legacy ASCII line may hold numbers for.
#[derive(Clone, Copy, PartialEq)]
enum Section {
    None,
    Points,
    Polygons,
    TriangleStrips,
}

#[derive(Clone, Copy, PartialEq)]
enum Data {
    None,
    Colors,
    Normals,
}

/// The digits after `keyword` and at least one space:
/// `/^keyword[ ]+(\d+)/`.
fn has_count(line: &str, keyword: &str) -> bool {
    after_spaces(line, keyword).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// What follows `prefix` and `[ ]+`.
fn after_spaces<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(prefix)?;
    let trimmed = rest.trim_start_matches(' ');
    (trimmed.len() < rest.len()).then_some(trimmed)
}

/// What follows `(\w+)[ ]+`.
fn after_word(rest: &str) -> Option<&str> {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let end = rest.find(|c| !is_word(c))?;
    if end == 0 {
        return None;
    }
    after_spaces(&rest[end..], "")
}

/// The numbers of a line, in threes, unless `/^[^\d.\s-]+/` says it starts
/// with something else.
fn triples(line: &str) -> Vec<[f64; 3]> {
    let is_number = |c: char| c.is_ascii_digit() || c == '.' || c == '-' || is_js_whitespace(c);
    if line.starts_with(|c| !is_number(c)) {
        return Vec::new();
    }
    let values: Vec<f64> = split_whitespace_runs(line)
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(parse_float)
        .collect();
    values.as_chunks::<3>().0.to_vec()
}

/// `/^(\d+)\s+([\s\d]*)/`: how many vertices, and their indices. An index that
/// is missing is 0, as NaN is once it is in an index array.
fn connectivity(line: &str) -> Option<(usize, impl Fn(usize) -> u32 + '_)> {
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    let rest = line[digits..].trim_start_matches(is_js_whitespace);
    if digits == 0 || rest.len() == line.len() - digits {
        return None;
    }
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && !is_js_whitespace(c))
        .unwrap_or(rest.len());
    let indices = split_whitespace_runs(&rest[..end]);
    // No polygon has more vertices than its line has numbers.
    let count = parse_int(&line[..digits]).min(1e9) as usize;
    Some((count, move |i: usize| {
        let index = indices.get(i).map_or(f64::NAN, |index| parse_int(index));
        to_int32(index) as u32
    }))
}

fn srgb([r, g, b]: [f64; 3]) -> [f64; 3] {
    let mut color = Color::default();
    color.set_rgb(r, g, b, ColorSpace::Srgb);
    [color.r, color.g, color.b]
}

/// `parseASCII( data )`.
fn parse_ascii(data: &str) -> Result<BufferGeometry, Error> {
    // connectivity of the triangles
    let mut indices: Vec<u32> = Vec::new();
    // triangles vertices
    let mut positions: Vec<f32> = Vec::new();
    // red, green, blue colors in the range 0 to 1
    let mut colors: Vec<[f64; 3]> = Vec::new();
    // normal vector, one per vertex
    let mut normals: Vec<f32> = Vec::new();

    let mut section = Section::None;
    // `inPointDataSection || inCellDataSection`: nothing ends either.
    let mut in_data_section = false;
    let mut data_kind = Data::None;

    for line in data.split('\n') {
        let line = line.trim_matches(is_js_whitespace);

        if line.starts_with("DATASET") {
            check_dataset(line)?;
        } else if section == Section::Points {
            // get the vertices
            positions.extend(triples(line).into_iter().flatten().map(|v| v as f32));
        } else if section != Section::None {
            if let Some((count, index)) = connectivity(line) {
                // A count the line cannot hold would be all missing indices.
                if count > line.len() {
                    return Err(error(format!("a polygon of {count} vertices")));
                }
                // split the polygon in numVertices - 2 triangles
                for j in 0..count.saturating_sub(2) {
                    indices.extend(match section {
                        Section::Polygons => [index(0), index(j + 1), index(j + 2)],
                        _ if j % 2 == 1 => [index(j), index(j + 2), index(j + 1)],
                        _ => [index(j), index(j + 1), index(j + 2)],
                    });
                }
            }
        } else if in_data_section {
            match data_kind {
                Data::Colors => colors.extend(triples(line).into_iter().map(srgb)),
                Data::Normals => {
                    normals.extend(triples(line).into_iter().flatten().map(|v| v as f32));
                }
                Data::None => {}
            }
        }

        if line.starts_with("POLYGONS ") {
            section = Section::Polygons;
        } else if line.starts_with("POINTS ") {
            section = Section::Points;
        } else if line.starts_with("TRIANGLE_STRIPS ") {
            section = Section::TriangleStrips;
        } else if has_count(line, "POINT_DATA") || has_count(line, "CELL_DATA") {
            section = Section::None;
            in_data_section = true;
        } else if after_spaces(line, "COLOR_SCALARS")
            .and_then(after_word)
            .is_some_and(|rest| rest.starts_with('3'))
        {
            section = Section::None;
            data_kind = Data::Colors;
        } else if after_spaces(line, "NORMALS")
            .and_then(after_word)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
        {
            section = Section::None;
            data_kind = Data::Normals;
        }
    }

    let vertices = positions.len() / 3;
    if indices.iter().any(|&index| index as usize >= vertices) {
        return Err(error("an index is past the last point"));
    }

    let mut geometry = BufferGeometry::new();
    let (color_count, index_count) = (colors.len() * 3, indices.len());
    let position_count = positions.len();
    geometry.set_index(&indices);
    geometry.set_attribute("position", float_attribute(positions));
    if normals.len() == position_count {
        geometry.set_attribute("normal", float_attribute(normals));
    }

    let to_f32 = |rgb: [f64; 3]| rgb.map(|c| c as f32);
    if color_count != index_count {
        // stagger
        if color_count == position_count {
            let colors = colors.into_iter().flat_map(to_f32).collect();
            geometry.set_attribute("color", float_attribute(colors));
        }
    } else {
        // cell: as many colours as triangles
        geometry = geometry.to_non_indexed();
        let colors = colors
            .into_iter()
            .flat_map(|rgb| [to_f32(srgb(rgb)); 3])
            .flatten()
            .collect();
        geometry.set_attribute("color", float_attribute(colors));
    }
    Ok(geometry)
}

// ---------------------------------------------------------------------------
// Legacy, binary
// ---------------------------------------------------------------------------

/// The big-endian values of a legacy binary file.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn word(&self, at: usize) -> Result<[u8; 4], Error> {
        at.checked_add(4)
            .and_then(|end| self.0.get(at..end))
            .map(|bytes| bytes.try_into().expect("four bytes"))
            .ok_or_else(|| error("the file ends before its data does"))
    }

    /// `count` vectors of three floats from `at`.
    fn vectors(&self, at: usize, count: usize) -> Result<Vec<f32>, Error> {
        let mut values = Vec::new();
        for i in 0..count.saturating_mul(3) {
            values.push(f32::from_be_bytes(self.word(at + i * 4)?));
        }
        Ok(values)
    }
}

/// `parseBinary( data )`.
fn parse_binary(data: &[u8]) -> Result<BufferGeometry, Error> {
    let reader = Reader(data);
    // Points and normals, by default, are empty
    let mut points = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();

    // `findString( buffer, start )`: the line, and where the next starts.
    let find_string = |start: usize| {
        let rest = data.get(start..).unwrap_or(&[]);
        let end = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
        (String::from_utf8_lossy(&rest[..end]), start + end + 1)
    };

    let mut index = 0;
    while index < data.len() {
        // Get a string
        let (line, mut next) = find_string(index);
        // `parseInt( line.split( ' ' )[ i ], 10 )`
        let number = |i: usize| {
            let number = line.split(' ').nth(i).map_or(f64::NAN, parse_int);
            if (0.0..=data.len() as f64).contains(&number) {
                Ok(number as usize)
            } else {
                Err(error(format!("not a size this file can have: {line}")))
            }
        };

        if line.starts_with("DATASET") {
            check_dataset(&line)?;
        } else if line.starts_with("POINTS") {
            // Add the points
            let count = number(1)?;
            points = reader.vectors(next, count)?;
            next += count * 12 + 1;
        } else if line.starts_with("TRIANGLE_STRIPS") || line.starts_with("POLYGONS") {
            let strips = line.starts_with("TRIANGLE_STRIPS");
            let (count, size) = (number(1)?, number(2)?);
            let mut faces = Faces::new(count, size)?;
            let mut at = next;
            for _ in 0..count {
                // For each strip, read the first value, then record that many
                // more points
                let index_count = i32::from_be_bytes(reader.word(at)?).max(0) as usize;
                at += 4;
                let mut strip = Vec::new();
                for _ in 0..index_count {
                    strip.push(u32::from_be_bytes(reader.word(at)?));
                    at += 4;
                }
                let triangles = index_count.saturating_sub(2);
                faces.push(&strip, triangles, strips);
            }
            indices = faces.indices;
            // increment our next pointer
            next += size * 4 + 1;
        } else if line.starts_with("POINT_DATA") {
            let count = number(1)?;
            // Grab the next line
            next = find_string(next).1;
            // Now grab the binary data
            normals = reader.vectors(next, count)?;
            // Increment past our data
            next += count * 12;
        }
        index = next;
    }

    build_geometry(points, normals, indices)
}

/// The `Uint32Array` of indices, made for as many triangles as the faces ought
/// to have: what is written past its end is dropped, what is not written is 0.
struct Faces {
    indices: Vec<u32>,
    at: usize,
}

impl Faces {
    /// `new Uint32Array( 3 * size - 9 * faces )`.
    fn new(faces: usize, size: usize) -> Result<Self, Error> {
        let length = (3 * size)
            .checked_sub(9 * faces)
            .ok_or_else(|| error("a face has fewer than three vertices"))?;
        Ok(Self {
            indices: vec![0; length],
            at: 0,
        })
    }

    /// The triangles of a strip, or of a polygon as a fan.
    fn push(&mut self, face: &[u32], triangles: usize, strip: bool) {
        for j in 0..triangles {
            let corners = match strip {
                true if j % 2 == 1 => [j, j + 2, j + 1],
                true => [j, j + 1, j + 2],
                false => [0, j + 1, j + 2],
            };
            for corner in corners {
                if let Some(index) = self.indices.get_mut(self.at) {
                    *index = face.get(corner).copied().unwrap_or(0);
                }
                self.at += 1;
            }
        }
    }
}

fn build_geometry(
    points: Vec<f32>,
    normals: Vec<f32>,
    indices: Vec<u32>,
) -> Result<BufferGeometry, Error> {
    let vertices = points.len() / 3;
    if indices.iter().any(|&index| index as usize >= vertices) {
        return Err(error("an index is past the last point"));
    }
    let mut geometry = BufferGeometry::new();
    geometry.set_index_attribute(Index::U32(indices));
    let has_normals = normals.len() == points.len();
    geometry.set_attribute("position", float_attribute(points));
    if has_normals {
        geometry.set_attribute("normal", float_attribute(normals));
    }
    Ok(geometry)
}

// ---------------------------------------------------------------------------
// XML
// ---------------------------------------------------------------------------

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|child| child.has_tag_name(name))
}

/// `element[ '#text' ]`: the first text in it that is not blank.
fn text<'a>(node: Node<'a, '_>) -> &'a str {
    node.children()
        .filter(Node::is_text)
        .filter_map(|child| child.text())
        .map(|text| text.trim_matches(is_js_whitespace))
        .find(|text| !text.is_empty())
        .unwrap_or("")
}

/// How the root element says its arrays are stored.
struct Encoding {
    /// The bytes of one number of a block's header: `header_type`.
    header_bytes: usize,
    compressed: bool,
}

/// A `DataArray` and where its data is.
struct DataArray<'a, 'input> {
    node: Node<'a, 'input>,
    text: &'a str,
    binary: bool,
}

/// `parseXML( stringFile )`.
fn parse_xml(file: &str) -> Result<BufferGeometry, Error> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document = roxmltree::Document::parse_with_options(file, options)
        .map_err(|reason| error(format!("the XML is malformed: {reason}")))?;
    let root = document.root_element();

    let poly_data = child(root, "PolyData").ok_or_else(|| error("Unsupported DATASET type"))?;
    let pieces: Vec<Node> = poly_data
        .children()
        .filter(|child| child.has_tag_name("Piece"))
        .collect();
    let &[piece] = pieces.as_slice() else {
        return Err(error(format!(
            "PolyData of {} Pieces; only one is read",
            pieces.len()
        )));
    };
    let encoding = Encoding {
        header_bytes: match root.attribute("header_type") {
            Some("UInt64") => 8,
            Some("UInt32") => 4,
            _ => 0,
        },
        compressed: root.has_attribute("compressor"),
    };

    let arrays = |section: &str| -> Vec<Node> {
        child(piece, section).map_or(Vec::new(), |section| {
            section
                .children()
                .filter(|child| child.has_tag_name("DataArray"))
                .collect()
        })
    };

    // Each array's part of the appended data runs to the start of the next, in
    // this order of the sections.
    let mut appended = Vec::new();
    if let Some(data) = child(root, "AppendedData") {
        // The data follows a `_`.
        let data = text(data).get(1..).unwrap_or("");
        let nodes: Vec<Node> = [
            "PointData",
            "CellData",
            "Points",
            "Verts",
            "Lines",
            "Strips",
            "Polys",
        ]
        .into_iter()
        .flat_map(arrays)
        .collect();
        let offset = |node: Option<&Node>, missing: usize| {
            node.and_then(|node| node.attribute("offset"))
                .map_or(missing, |offset| parse_int(offset) as usize)
                .min(data.len())
        };
        for (i, node) in nodes.iter().enumerate() {
            let range = offset(Some(node), 0)..offset(nodes.get(i + 1), data.len());
            appended.push((node.id(), data.get(range).unwrap_or("")));
        }
    }
    // An array's values, or nothing when it is empty or of a type upstream
    // does not read.
    let values = |node: Node| -> Result<Option<Vec<f64>>, Error> {
        let in_appended = appended.iter().find(|(id, _)| *id == node.id());
        let array = DataArray {
            node,
            text: in_appended.map_or_else(|| text(node), |(_, text)| text),
            binary: in_appended.is_some() || node.attribute("format") == Some("binary"),
        };
        if array.text.is_empty() {
            return Ok(None);
        }
        array.parse(&encoding)
    };

    let count = |name: &str| {
        let count = piece.attribute(name).map_or(f64::NAN, parse_int);
        if count > file.len() as f64 {
            return Err(error(format!("{name} is more than the file can hold")));
        }
        Ok(count.max(0.0) as usize)
    };
    // `new Float32Array( vectors * NumberOfComponents ).set( values )`
    let vectors = |node: Node, vectors: usize| -> Result<Vec<f32>, Error> {
        let components = node.attribute("NumberOfComponents").map_or(0.0, parse_int);
        let length = vectors * components.clamp(0.0, 64.0) as usize;
        let mut array: Vec<f32> = values(node)?
            .ok_or_else(|| error("a DataArray has no data of a type that is read"))?
            .into_iter()
            .map(|value| value as f32)
            .collect();
        if array.len() > length {
            return Err(error("a DataArray holds more than its points"));
        }
        array.resize(length, 0.0);
        Ok(array)
    };

    let number_of_points = count("NumberOfPoints")?;
    let mut points = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();

    if number_of_points > 0 {
        let name = child(piece, "PointData").and_then(|section| section.attribute("Normals"));
        if let Some(name) = name {
            for node in arrays("PointData") {
                if node.attribute("Name") == Some(name) {
                    normals = vectors(node, number_of_points)?;
                }
            }
        }
        if let &[node] = arrays("Points").as_slice() {
            points = vectors(node, number_of_points)?;
        }
    }

    for (section, number, strips) in [
        ("Strips", "NumberOfStrips", true),
        ("Polys", "NumberOfPolys", false),
    ] {
        let faces = count(number)?;
        let nodes = arrays(section);
        if faces == 0 || nodes.is_empty() {
            continue;
        }
        // connectivity, then offsets: where each face ends
        let mut integers = nodes.iter().take(2).map(|&node| {
            let values = values(node)?.ok_or_else(|| error("a DataArray has no integers"))?;
            Ok::<_, Error>(values.into_iter().map(to_int32).collect::<Vec<i32>>())
        });
        let (Some(connectivity), Some(offsets)) =
            (integers.next().transpose()?, integers.next().transpose()?)
        else {
            return Err(error(format!("{section} has no connectivity or offsets")));
        };
        indices = xml_indices(&connectivity, &offsets, faces, strips)?;
    }

    build_geometry(points, normals, indices)
}

fn xml_indices(
    connectivity: &[i32],
    offsets: &[i32],
    count: usize,
    strips: bool,
) -> Result<Vec<u32>, Error> {
    let mut faces = Faces::new(count, count + connectivity.len())?;
    let mut start = 0;
    for &end in offsets.iter().take(count) {
        let length = usize::try_from(end - start).unwrap_or(0);
        // Upstream reads every strip from the start of `connectivity`.
        let from = if strips { 0 } else { start.max(0) as usize };
        let face: Vec<u32> = connectivity
            .iter()
            .skip(from)
            .take(length)
            .map(|&index| index as u32)
            .collect();
        faces.push(&face, length.min(face.len()).saturating_sub(2), strips);
        start = end;
    }
    Ok(faces.indices)
}

impl DataArray<'_, '_> {
    /// `parseDataArray( ele, compressed )`. An `f64` holds every `f32` and
    /// `i32` there is.
    fn parse(&self, encoding: &Encoding) -> Result<Option<Vec<f64>>, Error> {
        let kind = self.node.attribute("type").unwrap_or("");
        if !matches!(kind, "Float32" | "Int32" | "Int64") {
            return Ok(None);
        }

        if !self.binary {
            let numbers = self
                .text
                .split(is_js_whitespace)
                .filter(|number| !number.is_empty())
                .map(|number| number.parse::<f64>().unwrap_or(f64::NAN));
            return Ok(Some(match kind {
                "Float32" => numbers.map(|v| f64::from(v as f32)).collect(),
                _ => numbers.map(|v| f64::from(to_int32(v))).collect(),
            }));
        }

        let bytes = decode_base64(self.text)?;
        let bytes = if encoding.compressed {
            decompress_blocks(&bytes, encoding.header_bytes)?
        } else {
            // [#bytes][DATA]
            bytes.get(encoding.header_bytes..).unwrap_or(&[]).to_vec()
        };
        if !bytes.len().is_multiple_of(4) {
            return Err(error("a DataArray ends within a number"));
        }
        let words = bytes.as_chunks::<4>().0.iter().copied();
        Ok(Some(match kind {
            "Float32" => words.map(|w| f64::from(f32::from_le_bytes(w))).collect(),
            "Int32" => words.map(|w| f64::from(i32::from_le_bytes(w))).collect(),
            // The low half of each.
            _ => words
                .step_by(2)
                .map(|w| f64::from(i32::from_le_bytes(w)))
                .collect(),
        }))
    }
}

/// A compressed array: `[#blocks][#u-size][#p-size][#c-size-1]…[DATA]`, where
/// each token is an integer of the header's type and the data is the blocks,
/// zlib each, one after the other.
fn decompress_blocks(bytes: &[u8], header_bytes: usize) -> Result<Vec<u8>, Error> {
    let truncated = || error("a compressed DataArray ends before its data does");
    if header_bytes == 0 {
        return Err(error("compressed data without a header_type"));
    }
    let token = |i: usize| {
        let bytes = bytes.get(i * header_bytes..(i + 1) * header_bytes)?;
        let low = u32::from_le_bytes(bytes[..4].try_into().expect("four bytes"));
        Some(low as usize)
    };
    let blocks = token(0).ok_or_else(truncated)?;

    // The header is base64 of its own, so it is padded to three bytes.
    let mut at = (blocks + 3)
        .saturating_mul(header_bytes)
        .next_multiple_of(3);
    let mut data = Vec::new();
    for block in 0..blocks {
        let size = token(block + 3).ok_or_else(truncated)?;
        let compressed = bytes.get(at..at + size).ok_or_else(truncated)?;
        let block = miniz_oxide::inflate::decompress_to_vec_zlib(compressed)
            .map_err(|reason| error(format!("a compressed block is malformed: {reason}")))?;
        data.extend(block);
        at += size;
    }
    Ok(data)
}

/// `Base64toByteArray( b64 )`: two streams in a row are read as one, the
/// padding between them as zeros.
fn decode_base64(text: &str) -> Result<Vec<u8>, Error> {
    let text = text.as_bytes();
    if !text.len().is_multiple_of(4) {
        return Err(error("Invalid string. Length must be a multiple of 4"));
    }
    let padding = match text {
        [.., b'=', _] => 2,
        [.., b'='] => 1,
        _ => 0,
    };
    let value = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => 0,
        }
    };
    let mut bytes: Vec<u8> = text
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|four| {
            let bits = four.iter().fold(0, |bits, &c| bits << 6 | value(c));
            let [_, a, b, c] = bits.to_be_bytes();
            [a, b, c]
        })
        .collect();
    bytes.truncate(bytes.len() - padding);
    Ok(bytes)
}
