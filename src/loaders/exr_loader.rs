//! Port of `three.js/examples/jsm/loaders/EXRLoader.js` — the OpenEXR
//! (`.exr`) decoder.
//!
//! What is ported is single-part files, stored as scanlines or as tiles, with
//! `HALF` or `FLOAT` channels, uncompressed or under the three lossless byte
//! codecs: RLE, ZIPS and ZIP. The channels are upstream's: `R`/`G`/`B` with or
//! without `A`, a luminance `Y` spread over the three, and `Y`/`RY`/`BY`.
//! The output is always RGBA, upstream's default `outputFormat`.
//!
//! **Not ported**, and reported as an error rather than decoded wrongly: the
//! PIZ, PXR24, B44/B44A and DWAA/DWAB codecs, deep data and multi-part files,
//! and `setOutputFormat()`'s `RGFormat` and `RedFormat`. (Three rejects
//! `RIPMAP_LEVELS` tiles too.)
//!
//! `tests/exr/gen.mjs` runs `EXRLoader.parse` under node and
//! `tests/exr_loader.rs` holds this decoder to its output bit for bit.

use std::path::Path;

use super::hdr_loader::HdrData;
use super::loader::LoaderSettings;
use crate::error::Error;
use crate::extras::{from_half_float, to_half_float};
use crate::math::ColorSpace;
use crate::textures::{MinFilter, Texture, TextureFilter, TextureType};

/// The most a deflate stream can expand by, which bounds the pixels a file of
/// a given length can hold. RLE's bound, 64, is below it.
const MAX_EXPANSION: usize = 1032;

/// `EXRLoader.parse()`'s return value, less the fields that are constants
/// (`format: RGBAFormat`, `colorSpace: LinearSRGBColorSpace`,
/// `minFilter`/`magFilter: LinearFilter`, `generateMipmaps: false`,
/// `flipY: false`).
#[derive(Debug, Clone)]
pub struct ExrTexData {
    /// The data window's width, in texels.
    pub width: u32,
    /// The data window's height, in texels.
    pub height: u32,
    /// The decoded RGBA texels, **bottom row first**: upstream writes the
    /// file's line `y` to row `height - 1 - y`, which is why its texture has
    /// `flipY` off.
    pub data: HdrData,
}

/// `new EXRLoader()`.
#[derive(Debug, Clone)]
pub struct ExrLoader {
    pub(super) settings: LoaderSettings,
    texture_type: TextureType,
}

impl Default for ExrLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl ExrLoader {
    /// `new EXRLoader()` — `type = HalfFloatType`.
    pub fn new() -> Self {
        Self {
            settings: LoaderSettings::default(),
            texture_type: TextureType::HalfFloat,
        }
    }

    /// `loader.setDataType( value )`. Only `HalfFloatType` and `FloatType` are
    /// legal; upstream logs an error from `parse()` for any other.
    pub fn set_data_type(&mut self, texture_type: TextureType) -> Result<&mut Self, Error> {
        if !matches!(texture_type, TextureType::HalfFloat | TextureType::Float) {
            return Err(Error::UnsupportedTextureType {
                what: "EXR",
                texture_type,
            });
        }
        self.texture_type = texture_type;
        Ok(self)
    }

    /// `loader.type` — `HalfFloatType` or `FloatType`.
    pub fn data_type(&self) -> TextureType {
        self.texture_type
    }

    /// `loader.load( url )` — the file, decoded, as the `DataTexture`
    /// `DataTextureLoader` builds from `parse()`'s result: linear colour,
    /// `LinearFilter` on both, no mip chain and `flipY = false`.
    pub fn load<P: AsRef<Path>>(&self, path: P) -> Result<Texture, Error> {
        let ExrTexData {
            width,
            height,
            data,
        } = self
            .settings
            .load_with(path.as_ref(), |_, bytes| self.parse(&bytes))?;

        let texture = match &data {
            HdrData::HalfFloat(data) => Texture::data_rgba16float(width, height, data),
            HdrData::Float(data) => Texture::data_rgba32float(width, height, data),
        };
        texture.set_color_space(ColorSpace::LinearSrgb);
        texture.set_flip_y(false);
        texture.set_generate_mipmaps(false);
        texture.set_min_filter(MinFilter::Linear);
        texture.set_mag_filter(TextureFilter::Linear);
        Ok(texture)
    }

    /// `EXRLoader.parse( buffer )`.
    pub fn parse(&self, buffer: &[u8]) -> Result<ExrTexData, Error> {
        let mut reader = Reader {
            data: buffer,
            at: 0,
        };
        let header = parse_header(&mut reader)?;
        let layout = Layout::new(&header, buffer.len())?;
        let (width, height) = (header.width, header.height);
        let len = width * height * 4;

        let data = match self.texture_type {
            TextureType::Float => {
                let mut out = vec![if layout.fill { 1.0 } else { 0.0 }; len];
                decode(&header, &layout, reader, &mut out, |sample| match sample {
                    Sample::Half(half) => from_half_float(half),
                    Sample::Float(value) => value,
                })?;
                if layout.luminance {
                    for texel in out.as_chunks_mut::<4>().0 {
                        (texel[1], texel[2]) = (texel[0], texel[0]);
                    }
                }
                if layout.y_cb_cr {
                    for texel in out.as_chunks_mut::<4>().0 {
                        let rgb = y_cb_cr_to_rgb([texel[0], texel[1], texel[2]]);
                        for (out, value) in texel.iter_mut().zip(rgb) {
                            *out = value as f32;
                        }
                    }
                }
                HdrData::Float(out)
            }
            _ => {
                let mut out = vec![if layout.fill { 0x3c00 } else { 0 }; len];
                decode(&header, &layout, reader, &mut out, |sample| match sample {
                    Sample::Half(half) => half,
                    Sample::Float(value) => to_half_float(f64::from(value)),
                })?;
                if layout.luminance {
                    for texel in out.as_chunks_mut::<4>().0 {
                        (texel[1], texel[2]) = (texel[0], texel[0]);
                    }
                }
                if layout.y_cb_cr {
                    for texel in out.as_chunks_mut::<4>().0 {
                        let rgb =
                            y_cb_cr_to_rgb([texel[0], texel[1], texel[2]].map(from_half_float));
                        for (out, value) in texel.iter_mut().zip(rgb) {
                            *out = to_half_float(value);
                        }
                    }
                }
                HdrData::HalfFloat(out)
            }
        };

        Ok(ExrTexData {
            width: width as u32,
            height: height as u32,
            data,
        })
    }
}

/// Upstream's Rec. 709 luminance/chroma conversion, in doubles as JavaScript
/// computes it.
fn y_cb_cr_to_rgb([y, ry, by]: [f32; 3]) -> [f64; 3] {
    let (y, ry, by) = (f64::from(y), f64::from(ry), f64::from(by));
    let r = (1.0 + ry) * y;
    let b = (1.0 + by) * y;
    let g = (y - r * 0.2126 - b * 0.0722) / 0.7152;
    [r.max(0.0), g.max(0.0), b.max(0.0)]
}

fn error(reason: impl Into<String>) -> Error {
    Error::Exr {
        reason: reason.into(),
    }
}

/// The file's little-endian cursor: upstream's `DataView` and `offset`.
#[derive(Clone, Copy)]
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let bytes = self
            .at
            .checked_add(len)
            .and_then(|end| self.data.get(self.at..end))
            .ok_or_else(|| error("unexpected end of file."))?;
        self.at += len;
        Ok(bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        Ok(self.bytes(N)?.try_into().expect("bytes() returned N"))
    }

    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.array::<1>()?[0])
    }

    fn i32(&mut self) -> Result<i32, Error> {
        self.array().map(i32::from_le_bytes)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        self.array().map(u32::from_le_bytes)
    }

    /// `parseNullTerminatedString`.
    fn string(&mut self) -> Result<String, Error> {
        let len = self.data[self.at..]
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(|| error("unexpected end of file."))?;
        let string = String::from_utf8_lossy(self.bytes(len)?).into_owned();
        self.at += 1;
        Ok(string)
    }
}

#[derive(Clone, Copy)]
enum Compression {
    None,
    Rle,
    Zip,
}

struct Channel {
    name: String,
    pixel_type: i32,
}

struct Tiles {
    width: usize,
    height: usize,
    /// `MIPMAP_LEVELS`, with whether the level sizes round up.
    mipmap: Option<bool>,
}

struct Header {
    width: usize,
    height: usize,
    y_min: i32,
    compression: Compression,
    /// Scanlines in a chunk.
    block_height: usize,
    channels: Vec<Channel>,
    tiles: Option<Tiles>,
}

/// `parseHeader()`, for the attributes the decode reads.
fn parse_header(reader: &mut Reader) -> Result<Header, Error> {
    if reader.u32().ok() != Some(20000630) {
        return Err(error(
            "Provided file doesn't appear to be in OpenEXR format.",
        ));
    }
    let _version = reader.u8()?;
    let flags = reader.u8()?;
    reader.bytes(2)?;
    if flags & 8 != 0 {
        return Err(error("deep data is not supported by this port."));
    }
    if flags & 16 != 0 {
        return Err(error("multi-part files are not supported by this port."));
    }

    let (mut channels, mut compression, mut window, mut tiles) = (None, None, None, None);
    loop {
        let name = reader.string()?;
        if name.is_empty() {
            break;
        }
        let ty = reader.string()?;
        let size = reader.u32()? as usize;
        let mut value = Reader {
            data: reader.bytes(size)?,
            at: 0,
        };
        match (name.as_str(), ty.as_str()) {
            ("channels", "chlist") => channels = Some(parse_channels(&mut value)?),
            ("compression", "compression") => compression = Some(value.u8()?),
            ("dataWindow", "box2i") => {
                window = Some([value.i32()?, value.i32()?, value.i32()?, value.i32()?])
            }
            ("tiles", "tiledesc") => tiles = Some((value.u32()?, value.u32()?, value.u8()?)),
            _ => {}
        }
    }

    let missing = |what: &str| error(format!("the header has no {what} attribute."));
    let [x_min, y_min, x_max, y_max] = window.ok_or_else(|| missing("dataWindow"))?;
    let extent = |min: i32, max: i32| {
        usize::try_from(i64::from(max) - i64::from(min) + 1)
            .ok()
            .filter(|&extent| extent > 0)
            .ok_or_else(|| error("the data window is empty."))
    };

    let (compression, block_height) = match compression.ok_or_else(|| missing("compression"))? {
        0 => (Compression::None, 1),
        1 => (Compression::Rle, 1),
        2 => (Compression::Zip, 1),
        3 => (Compression::Zip, 16),
        other => {
            let name = match other {
                4 => "PIZ_COMPRESSION",
                5 => "PXR24_COMPRESSION",
                6 => "B44_COMPRESSION",
                7 => "B44A_COMPRESSION",
                8 => "DWAA_COMPRESSION",
                9 => "DWAB_COMPRESSION",
                _ => "undefined",
            };
            return Err(error(format!("{name} is unsupported")));
        }
    };

    let tiles = if flags & 2 != 0 {
        let (width, height, modes) = tiles.ok_or_else(|| missing("tiles"))?;
        if width == 0 || height == 0 {
            return Err(error("the tiles are empty."));
        }
        let mipmap = match modes & 0xf {
            0 => None,
            1 => Some(modes >> 4 == 1),
            _ => return Err(error("RIPMAP_LEVELS tiles currently unsupported.")),
        };
        Some(Tiles {
            width: width as usize,
            height: height as usize,
            mipmap,
        })
    } else {
        None
    };

    Ok(Header {
        width: extent(x_min, x_max)?,
        height: extent(y_min, y_max)?,
        y_min,
        compression,
        block_height,
        channels: channels.ok_or_else(|| missing("channels"))?,
        tiles,
    })
}

/// `parseChlist()`.
fn parse_channels(value: &mut Reader) -> Result<Vec<Channel>, Error> {
    let mut channels = Vec::new();
    loop {
        let name = value.string()?;
        if name.is_empty() {
            return Ok(channels);
        }
        let pixel_type = value.i32()?;
        if !(0..=2).contains(&pixel_type) {
            return Err(error(format!("unsupported pixelType {pixel_type}.")));
        }
        // pLinear, three reserved bytes, xSampling and ySampling.
        value.bytes(12)?;
        channels.push(Channel { name, pixel_type });
    }
}

/// One channel the output takes: where its samples start in a line, in bytes
/// per column, and the output component they go to.
struct Slot {
    byte_offset: usize,
    component: usize,
}

/// `setupDecoder()`'s view of the channels.
struct Layout {
    slots: Vec<Slot>,
    /// Bytes per column over every channel.
    total_bytes: usize,
    float: bool,
    /// Fill with ones: the file has no alpha of its own.
    fill: bool,
    /// `shouldExpand`: `Y` alone.
    luminance: bool,
    y_cb_cr: bool,
}

impl Layout {
    fn new(header: &Header, file_len: usize) -> Result<Self, Error> {
        let has = |name: &str| header.channels.iter().any(|channel| channel.name == name);
        let y_cb_cr = has("Y") && has("RY") && has("BY");
        let rgb = has("R") && has("G") && has("B");
        let luminance = !y_cb_cr && !rgb;
        if luminance && !has("Y") {
            return Err(error("file contains unsupported data channels."));
        }
        let component = |name: &str| match name {
            "Y" if !rgb || y_cb_cr => Some(0),
            "RY" if y_cb_cr => Some(1),
            "BY" if y_cb_cr => Some(2),
            "R" if rgb && !y_cb_cr => Some(0),
            "G" if rgb && !y_cb_cr => Some(1),
            "B" if rgb && !y_cb_cr => Some(2),
            "A" if rgb && !y_cb_cr => Some(3),
            _ => None,
        };

        let mut pixel_type = 0;
        let mut slots = Vec::new();
        let mut byte_offset = 0;
        for channel in &header.channels {
            // One type for the whole file, the last recognised channel's.
            if matches!(
                channel.name.as_str(),
                "BY" | "RY" | "Y" | "R" | "G" | "B" | "A"
            ) {
                pixel_type = channel.pixel_type;
            }
            if let Some(component) = component(&channel.name) {
                slots.push(Slot {
                    byte_offset,
                    component,
                });
            }
            byte_offset += channel.pixel_type as usize * 2;
        }
        if pixel_type == 0 {
            return Err(error("unsupported pixelType 0."));
        }

        header
            .width
            .checked_mul(header.height)
            .and_then(|texels| texels.checked_mul(byte_offset.max(1)))
            .filter(|&bytes| bytes <= file_len.saturating_mul(MAX_EXPANSION))
            .ok_or_else(|| error("the data window is larger than the file can hold."))?;

        Ok(Self {
            slots,
            total_bytes: byte_offset,
            float: pixel_type == 2,
            fill: y_cb_cr || luminance || !has("A"),
            luminance,
            y_cb_cr,
        })
    }
}

/// A sample as the file stores it.
enum Sample {
    Half(u16),
    Float(f32),
}

/// `parseScanline()` and `parseTiles()`: every chunk, into `out`.
fn decode<T>(
    header: &Header,
    layout: &Layout,
    mut reader: Reader,
    out: &mut [T],
    convert: impl Fn(Sample) -> T,
) -> Result<(), Error> {
    let (width, height) = (header.width, header.height);
    let mut write_block =
        |reader: &mut Reader, x: usize, y: usize, columns: usize, lines: usize| {
            let size = reader.u32()? as usize;
            let line_bytes = columns * layout.total_bytes;
            let stored = reader.bytes(size)?;
            // A chunk no smaller than its pixels is stored raw, whatever the
            // header's codec.
            let block = if size < lines * line_bytes {
                uncompress(header.compression, stored, lines * line_bytes)?
            } else {
                stored.to_vec()
            };
            for line in 0..lines {
                // The rows go in bottom-up.
                let row = (height - 1 - (y + line)) * width;
                for slot in &layout.slots {
                    let mut samples = Reader {
                        data: &block,
                        at: line * line_bytes + slot.byte_offset * columns,
                    };
                    for column in 0..columns {
                        let sample = if layout.float {
                            Sample::Float(f32::from_le_bytes(samples.array()?))
                        } else {
                            Sample::Half(u16::from_le_bytes(samples.array()?))
                        };
                        out[(row + x + column) * 4 + slot.component] = convert(sample);
                    }
                }
            }
            Ok::<_, Error>(())
        };

    if let Some(tiles) = &header.tiles {
        let (counts, offsets) = tile_counts(tiles, width, height);
        reader.bytes(offsets.saturating_mul(8))?;
        for _ in 0..counts.0 * counts.1 {
            let tile_x = reader.i32()?;
            let tile_y = reader.i32()?;
            // The level, which is the top one for the first tiles in a file.
            reader.bytes(8)?;
            let start = |tile: i32, size: usize, extent: usize| {
                usize::try_from(tile)
                    .ok()
                    .and_then(|tile| tile.checked_mul(size))
                    .filter(|&start| start < extent)
                    .ok_or_else(|| error("a tile is outside the data window."))
            };
            let x = start(tile_x, tiles.width, width)?;
            let y = start(tile_y, tiles.height, height)?;
            let (columns, lines) = (tiles.width.min(width - x), tiles.height.min(height - y));
            write_block(&mut reader, x, y, columns, lines)?;
        }
    } else {
        let blocks = height.div_ceil(header.block_height);
        reader.bytes(blocks.saturating_mul(8))?;
        for _ in 0..blocks {
            let y = usize::try_from(i64::from(reader.i32()?) - i64::from(header.y_min))
                .ok()
                .filter(|&y| y < height)
                .ok_or_else(|| error("a scanline is outside the data window."))?;
            write_block(
                &mut reader,
                0,
                y,
                width,
                header.block_height.min(height - y),
            )?;
        }
    }
    Ok(())
}

/// `calculateTileLevels()` and `calculateTiles()`: the top level's tiles each
/// way, and the tiles over every level, which is the offset table's length.
fn tile_counts(tiles: &Tiles, width: usize, height: usize) -> ((usize, usize), usize) {
    let largest = width.max(height);
    let levels = match tiles.mipmap {
        None => 1,
        Some(false) => largest.ilog2() + 1,
        Some(true) => largest.next_power_of_two().ilog2() + 1,
    };
    let round_up = tiles.mipmap == Some(true);
    let count = |level: u32, extent: usize, tile: usize| {
        let extent = if round_up {
            extent.div_ceil(1 << level)
        } else {
            extent >> level
        };
        extent.max(1).div_ceil(tile)
    };
    let total = (0..levels)
        .map(|level| count(level, width, tiles.width) * count(level, height, tiles.height))
        .sum();
    (
        (count(0, width, tiles.width), count(0, height, tiles.height)),
        total,
    )
}

/// `uncompressRLE()` and `uncompressZIP()`: the codec, then the predictor and
/// the byte interleave both share. `len` is what the block should come to; a
/// stream that runs past it is an error.
fn uncompress(compression: Compression, stored: &[u8], len: usize) -> Result<Vec<u8>, Error> {
    let mut raw = match compression {
        Compression::None => return Ok(stored.to_vec()),
        Compression::Rle => decode_run_length(stored, len)?,
        Compression::Zip => miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(stored, len)
            .map_err(|source| error(format!("invalid zlib data ({source}).")))?,
    };

    // predictor()
    for t in 1..raw.len() {
        raw[t] = raw[t - 1].wrapping_add(raw[t]).wrapping_sub(128);
    }
    // interleaveScalar()
    let (even, odd) = raw.split_at(raw.len().div_ceil(2));
    Ok((0..raw.len())
        .map(|s| if s % 2 == 0 { even[s / 2] } else { odd[s / 2] })
        .collect())
}

/// `decodeRunLength()`.
fn decode_run_length(stored: &[u8], len: usize) -> Result<Vec<u8>, Error> {
    let mut reader = Reader {
        data: stored,
        at: 0,
    };
    let mut out = Vec::with_capacity(len);
    while reader.at < stored.len() {
        let run = i32::from(reader.u8()? as i8);
        if run < 0 {
            out.extend_from_slice(reader.bytes(run.unsigned_abs() as usize)?);
        } else {
            let value = reader.u8()?;
            out.resize(out.len() + run as usize + 1, value);
        }
        if out.len() > len {
            return Err(error("a run-length block is longer than its pixels."));
        }
    }
    Ok(out)
}
