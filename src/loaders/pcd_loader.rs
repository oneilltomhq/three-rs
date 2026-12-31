//! Port of `three.js/examples/jsm/loaders/PCDLoader.js`: Point Cloud Library
//! files, `ascii`, `binary` and `binary_compressed`, as `Points`.
//!
//! The fields read are upstream's: `x y z`, `rgb`, `normal_x normal_y
//! normal_z`, `intensity` and `label`. A value the file does not have is NaN.
//!
//! Where the port differs:
//!
//! * the header's length is in bytes for every encoding. Upstream cuts an
//!   `ascii` file at that many characters, which loses the start of the data
//!   when a comment is not ASCII;
//! * a run of spaces separates two entries of a header line, where upstream
//!   makes an unnamed field of the space between.

use std::path::Path;
use std::rc::Rc;

use super::loader::LoaderSettings;
use super::obj_loader::{
    is_js_whitespace, parse_float, parse_int, points_material, split_whitespace_runs,
};
use crate::core::{BufferAttribute, BufferGeometry, ObjectRef, TypedArray};
use crate::error::Error;
use crate::math::{Color, ColorSpace};
use crate::objects::Points;

/// `new PCDLoader()`.
#[derive(Debug, Clone)]
pub struct PcdLoader {
    pub(super) settings: LoaderSettings,
    /// `loader.littleEndian`, true by default: the byte order of a binary
    /// file's values.
    pub little_endian: bool,
}

impl Default for PcdLoader {
    fn default() -> Self {
        Self {
            settings: LoaderSettings::default(),
            little_endian: true,
        }
    }
}

fn error(reason: impl Into<String>) -> Error {
    Error::Parse {
        loader: "PCDLoader",
        reason: reason.into(),
    }
}

/// A field of a point.
struct Field {
    name: String,
    /// `F`, `I` or `U`.
    kind: Option<char>,
    size: Option<usize>,
    /// Where it starts: in columns for `ascii`, in bytes of a point otherwise.
    offset: usize,
}

/// `PCDheader`, as far as it is used.
struct Header {
    data: String,
    length: usize,
    fields: Vec<Field>,
    points: usize,
    row_size: usize,
}

/// One attribute's worth of fields, as their places in the header.
type Triple = [Option<usize>; 3];

impl Header {
    /// `parseHeader( binaryData )`.
    fn parse(bytes: &[u8]) -> Result<Self, Error> {
        // `/[\r\n]DATA\s(\S*)\s/i`, in bytes: the header is ASCII.
        let (data, length) = (0..bytes.len())
            .filter(|&at| matches!(bytes[at], b'\r' | b'\n'))
            .find_map(|at| {
                let line = &bytes[at + 1..];
                let keyword = line.get(..4)?.eq_ignore_ascii_case(b"DATA");
                if !keyword || !line.get(4)?.is_ascii_whitespace() {
                    return None;
                }
                let end = 5 + line[5..].iter().position(u8::is_ascii_whitespace)?;
                let data = String::from_utf8_lossy(&line[5..end]).into_owned();
                Some((data, at + 1 + end + 1))
            })
            .ok_or_else(|| error("the header has no DATA line"))?;

        let text = String::from_utf8_lossy(&bytes[..length]);
        // The entries of the first `keyword` line.
        let entries = |keyword: &str| {
            text.split(['\r', '\n']).find_map(|line| {
                let start = line.get(..keyword.len())?;
                let rest = line[keyword.len()..].strip_prefix(' ')?;
                start
                    .eq_ignore_ascii_case(keyword)
                    .then(|| rest.split_ascii_whitespace().collect::<Vec<_>>())
            })
        };
        let numbers = |keyword: &str| {
            entries(keyword).map(|entries| entries.into_iter().map(parse_int).collect::<Vec<_>>())
        };
        // A count that is missing or malformed is no points.
        let first = |keyword: &str| numbers(keyword).and_then(|numbers| numbers.first().copied());

        let kinds = entries("TYPE").unwrap_or_default();
        let sizes = numbers("SIZE").unwrap_or_default();
        let counts = numbers("COUNT");

        let mut offset = 0;
        let mut fields = Vec::new();
        for (i, name) in entries("FIELDS")
            .unwrap_or_default()
            .into_iter()
            .enumerate()
        {
            let size = sizes.get(i).map(|&size| size as usize);
            fields.push(Field {
                name: name.to_string(),
                kind: kinds.get(i).and_then(|kind| kind.chars().next()),
                size,
                offset,
            });
            let count = match &counts {
                Some(counts) => counts.get(i).copied().unwrap_or(0.0) as usize,
                None => 1,
            };
            let width = if data == "ascii" {
                1
            } else {
                size.unwrap_or(0)
            };
            offset = width
                .checked_mul(count)
                .and_then(|width| offset.checked_add(width))
                .ok_or_else(|| error("a point is too large"))?;
        }

        let points = first("POINTS")
            .unwrap_or_else(|| first("WIDTH").unwrap_or(0.0) * first("HEIGHT").unwrap_or(0.0));
        Ok(Self {
            data,
            length,
            fields,
            points: points as usize,
            row_size: offset,
        })
    }

    fn index(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|field| field.name == name)
    }

    /// The three fields of a vector, when it has the first.
    fn triple(&self, names: [&str; 3]) -> Option<Triple> {
        let triple = names.map(|name| self.index(name));
        triple[0].map(|_| triple)
    }
}

/// The attributes being filled.
#[derive(Default)]
struct Cloud {
    position: Vec<f32>,
    normal: Vec<f32>,
    color: Vec<f32>,
    intensity: Vec<f32>,
    label: Vec<i32>,
}

impl Cloud {
    /// Reads one point: `value` is a field's number and `rgb` its colour
    /// bytes, red first.
    fn read(
        &mut self,
        wanted: &Wanted,
        mut value: impl FnMut(usize) -> Result<f64, Error>,
        mut rgb: impl FnMut(usize) -> Result<[u8; 3], Error>,
    ) -> Result<(), Error> {
        for (triple, into) in [
            (wanted.position, &mut self.position),
            (wanted.normal, &mut self.normal),
        ] {
            for field in triple.into_iter().flatten() {
                into.push(field.map_or(Ok(f64::NAN), &mut value)? as f32);
            }
        }
        if let Some(field) = wanted.rgb {
            let [r, g, b] = rgb(field)?.map(|c| f64::from(c) / 255.0);
            let mut color = Color::default();
            color.set_rgb(r, g, b, ColorSpace::Srgb);
            self.color
                .extend([color.r, color.g, color.b].map(|c| c as f32));
        }
        if let Some(field) = wanted.intensity {
            self.intensity.push(value(field)? as f32);
        }
        if let Some(field) = wanted.label {
            self.label.push(to_int32(value(field)?));
        }
        Ok(())
    }
}

/// Which of the file's fields each attribute is made of.
struct Wanted {
    position: Option<Triple>,
    normal: Option<Triple>,
    rgb: Option<usize>,
    intensity: Option<usize>,
    label: Option<usize>,
}

impl Wanted {
    fn is_empty(&self) -> bool {
        self.position.is_none()
            && self.normal.is_none()
            && self.rgb.is_none()
            && self.intensity.is_none()
            && self.label.is_none()
    }
}

/// ECMAScript `ToInt32`, what an `Int32Array` stores.
pub(super) fn to_int32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    value.trunc().rem_euclid(4_294_967_296.0) as u32 as i32
}

impl PcdLoader {
    /// `new PCDLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.loadAsync( url )`, synchronously.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<ObjectRef, Error> {
        self.settings
            .load_with(path.as_ref(), |_, bytes| self.parse(&bytes))
    }

    /// `loader.parse( data )`: a `Points` with `position`, `normal`, `color`,
    /// `intensity` and `label`, each when the file has it.
    pub fn parse(&self, data: &[u8]) -> Result<ObjectRef, Error> {
        let header = Header::parse(data)?;
        let wanted = Wanted {
            position: header.triple(["x", "y", "z"]),
            normal: header.triple(["normal_x", "normal_y", "normal_z"]),
            rgb: header.index("rgb"),
            intensity: header.index("intensity"),
            label: header.index("label"),
        };
        let body = &data[header.length..];
        let mut cloud = Cloud::default();

        match header.data.as_str() {
            _ if wanted.is_empty() => {}
            "ascii" => self.parse_ascii(&header, &wanted, body, &mut cloud)?,
            // normally data in PCD files are organized as array of structures:
            // XYZRGBXYZRGB
            "binary" => {
                let at = |field: &Field, point: usize| {
                    point
                        .checked_mul(header.row_size)?
                        .checked_add(field.offset)
                };
                self.parse_binary(&header, &wanted, body, at, &mut cloud)?;
            }
            // binary compressed PCD files organize their data as structure of
            // arrays: XXYYZZRGBRGB
            "binary_compressed" => {
                let body = decompress_body(body)?;
                let at = |field: &Field, point: usize| {
                    header
                        .points
                        .checked_mul(field.offset)?
                        .checked_add(point.checked_mul(field.size?)?)
                };
                self.parse_binary(&header, &wanted, &body, at, &mut cloud)?;
            }
            // Upstream makes an empty cloud of any other.
            _ => {}
        }

        // build geometry
        let mut geometry = BufferGeometry::new();
        let has_color = !cloud.color.is_empty();
        for (name, values, item_size) in [
            ("position", cloud.position, 3),
            ("normal", cloud.normal, 3),
            ("color", cloud.color, 3),
            ("intensity", cloud.intensity, 1),
        ] {
            if !values.is_empty() {
                geometry.set_attribute(name, BufferAttribute::new(values, item_size));
            }
        }
        if !cloud.label.is_empty() {
            let label = BufferAttribute::from_typed(TypedArray::I32(cloud.label), 1, false);
            geometry.set_attribute("label", label);
        }
        geometry.bounding_sphere = geometry.compute_bounding_sphere();

        // build material
        let mut material = points_material(0.005);
        material.size_attenuation = true;
        material.vertex_colors = has_color;

        // build point cloud
        Ok(Points::new(Rc::new(geometry), material))
    }

    fn parse_ascii(
        &self,
        header: &Header,
        wanted: &Wanted,
        body: &[u8],
        cloud: &mut Cloud,
    ) -> Result<(), Error> {
        for line in String::from_utf8_lossy(body).split('\n') {
            if line.is_empty() {
                continue;
            }
            let values = split_whitespace_runs(line.trim_matches(is_js_whitespace));
            let token = |field: usize| values.get(header.fields[field].offset).copied();
            let float = |field: usize| token(field).map_or(f64::NAN, parse_float);
            let value = |field: usize| {
                Ok(match wanted.label {
                    Some(label) if label == field => token(field).map_or(f64::NAN, parse_int),
                    _ => float(field),
                })
            };
            let rgb = |field: usize| {
                // treat float values as int
                // https://github.com/daavoo/pyntcloud/pull/204/commits/7b4205e64d5ed09abe708b2e91b615690c24d518
                let bits = match header.fields[field].kind {
                    Some('F') => (float(field) as f32).to_bits(),
                    _ => to_int32(float(field)) as u32,
                };
                let [_, r, g, b] = bits.to_be_bytes();
                Ok([r, g, b])
            };
            cloud.read(wanted, value, rgb)?;
        }
        Ok(())
    }

    /// Both binary encodings: `at` is where a field of a point starts.
    fn parse_binary(
        &self,
        header: &Header,
        wanted: &Wanted,
        body: &[u8],
        at: impl Fn(&Field, usize) -> Option<usize>,
        cloud: &mut Cloud,
    ) -> Result<(), Error> {
        let bytes = |field: usize, point: usize, size: usize| {
            at(&header.fields[field], point)
                .and_then(|at| body.get(at..at.checked_add(size)?))
                .ok_or_else(|| {
                    error(format!(
                        "the data ends before its {} points do",
                        header.points
                    ))
                })
        };
        for point in 0..header.points {
            let value = |field: usize| {
                let Field { kind, size, .. } = header.fields[field];
                // `_getDataView( dataview, offset, type, size )`
                macro_rules! number {
                    ($type:ty) => {{
                        let bytes = bytes(field, point, size_of::<$type>())?;
                        let bytes = bytes.try_into().expect("as many bytes as asked for");
                        f64::from(if self.little_endian {
                            <$type>::from_le_bytes(bytes)
                        } else {
                            <$type>::from_be_bytes(bytes)
                        })
                    }};
                }
                Ok(match (kind, size) {
                    (Some('F'), Some(8)) => number!(f64),
                    (Some('F'), _) => number!(f32),
                    (Some('I'), Some(1)) => number!(i8),
                    (Some('I'), Some(2)) => number!(i16),
                    (Some('I'), _) => number!(i32),
                    (Some('U'), Some(1)) => number!(u8),
                    (Some('U'), Some(2)) => number!(u16),
                    (Some('U'), _) => number!(u32),
                    _ => f64::NAN,
                })
            };
            let rgb = |field: usize| {
                let bytes = bytes(field, point, 3)?;
                Ok([bytes[2], bytes[1], bytes[0]])
            };
            cloud.read(wanted, value, rgb)?;
        }
        Ok(())
    }
}

/// A `binary_compressed` file's data: the two sizes, then LZF.
fn decompress_body(body: &[u8]) -> Result<Vec<u8>, Error> {
    let size = |at: usize| {
        let bytes = body.get(at..at + 4)?.try_into().expect("four bytes");
        Some(u32::from_le_bytes(bytes) as usize)
    };
    let (Some(compressed), Some(decompressed)) = (size(0), size(4)) else {
        return Err(error("the data has no sizes"));
    };
    let data = body[8..]
        .get(..compressed)
        .ok_or_else(|| error("the data is shorter than its compressed size"))?;
    decompress_lzf(data, decompressed)
}

/// `decompressLZF( inData, outLength )`, from
/// <https://gitlab.com/taketwo/three-pcd-loader/blob/master/decompress-lzf.js>.
/// Data that ends early is an error here; upstream leaves the rest zero.
fn decompress_lzf(data: &[u8], out_length: usize) -> Result<Vec<u8>, Error> {
    let invalid = || error("Invalid compressed data");
    let too_small = || error("Output buffer is not large enough");
    let mut out: Vec<u8> = Vec::new();
    let mut at = 0;
    let mut next = |count: usize| {
        let bytes = data.get(at..at + count).ok_or_else(invalid)?;
        at += count;
        Ok::<_, Error>(bytes)
    };

    while let Ok(&[control]) = next(1) {
        let control = usize::from(control);
        if control < 1 << 5 {
            let literal = next(control + 1)?;
            if out.len() + literal.len() > out_length {
                return Err(too_small());
            }
            out.extend_from_slice(literal);
        } else {
            let mut length = control >> 5;
            if length == 7 {
                length += usize::from(next(1)?[0]);
            }
            let length = length + 2;
            let distance = ((control & 0x1f) << 8) + usize::from(next(1)?[0]) + 1;
            if out.len() + length > out_length {
                return Err(too_small());
            }
            let from = out.len().checked_sub(distance).ok_or_else(invalid)?;
            // It may run into what it writes.
            for i in from..from + length {
                out.push(out[i]);
            }
        }
    }
    if out.len() < out_length {
        return Err(invalid());
    }
    Ok(out)
}
