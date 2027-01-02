//! Port of `three.js/examples/jsm/loaders/IESLoader.js` — an IES LM-63
//! photometric profile, as
//! [`IesSpotLight`](crate::lights::IesSpotLight) samples one.
//!
//! The sampling is upstream's: the candela table times its multiplier, ballast
//! factor and ballast-lamp factor, over its peak; its horizontal angles shifted
//! to start at 0, closed at 360 degrees where a wider than half range leaves
//! that row out, and mirrored around the cycle where it is narrower.
//!
//! Upstream reads line by line and needs every block of numbers to end at the
//! end of a line: one that does not throws or never returns. Here the numbers
//! are read across lines, and a file that runs out of them, or holds something
//! that is not a number, is an [`Error::Ies`]. As upstream, a `TILT=<file>` is
//! ignored, and `TILT=INCLUDE` data is read and not applied.
//!
//! Not ported: `Loader`'s `manager`, `path` and `crossOrigin`, and the
//! callback-style `load()` — this one is synchronous and returns the result.
//! `tests/loaders_ies.rs` compares the texels with three's own, run under node
//! by `tools/ies_reference.mjs`.

use std::path::Path;

use super::loader::LoaderSettings;
use super::lut_text::to_uint8;
use crate::error::Error;
use crate::extras::to_half_float;
use crate::math::math_utils::lerp;
use crate::textures::{MinFilter, Texture, TextureFilter, TextureType, Wrapping};

/// `new IESLoader()`.
#[derive(Debug, Clone)]
pub struct IesLoader {
    pub(super) settings: LoaderSettings,
    texture_type: TextureType,
}

impl Default for IesLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl IesLoader {
    /// `new IESLoader()` — `type = HalfFloatType`.
    pub fn new() -> Self {
        Self {
            settings: LoaderSettings::default(),
            texture_type: TextureType::HalfFloat,
        }
    }

    /// `loader.type = type`: `HalfFloatType`, `FloatType` or
    /// `UnsignedByteType`. Upstream logs an error at `parse()` for anything
    /// else; here it is refused where the mistake is made.
    ///
    /// A `FloatType` profile is `r32float`, which WebGPU only filters with the
    /// `float32-filterable` feature, as in a browser.
    pub fn set_type(&mut self, texture_type: TextureType) -> Result<&mut Self, Error> {
        if !matches!(
            texture_type,
            TextureType::HalfFloat | TextureType::Float | TextureType::UnsignedByte
        ) {
            return Err(Error::UnsupportedTextureType {
                what: "IES",
                texture_type,
            });
        }
        self.texture_type = texture_type;
        Ok(self)
    }

    /// `loader.load( url )`, synchronously: the file at `path` through
    /// [`parse`](Self::parse).
    pub fn load(&self, path: impl AsRef<Path>) -> Result<Texture, Error> {
        self.settings.load_with(path.as_ref(), |_, bytes| {
            self.parse(&String::from_utf8_lossy(&bytes))
        })
    }

    /// `loader.parse( text )`: the profile as a one-channel texture. X holds
    /// the vertical angle from 0 to 180 degrees inclusively, Y the horizontal
    /// angle from 0 to 359 degrees, which wraps around, or a single row for a
    /// symmetric profile.
    pub fn parse(&self, text: &str) -> Result<Texture, Error> {
        let data = IesLamp::parse(text)?.values();
        let height = (data.len() / VERTICAL_SAMPLES) as u32;
        let width = VERTICAL_SAMPLES as u32;
        let texture = match self.texture_type {
            TextureType::UnsignedByte => {
                let data: Vec<u8> = data
                    .iter()
                    .map(|v| to_uint8((v * 255.0).min(255.0)))
                    .collect();
                Texture::data_r8(width, height, &data)
            }
            TextureType::Float => {
                let data: Vec<f32> = data.iter().map(|v| *v as f32).collect();
                Texture::data_r32float(width, height, &data)
            }
            _ => {
                let data: Vec<u16> = data.iter().map(|v| to_half_float(*v)).collect();
                Texture::data_r16float(width, height, &data)
            }
        };
        texture.set_min_filter(MinFilter::Linear);
        texture.set_mag_filter(TextureFilter::Linear);
        texture.set_wrapping(Wrapping::ClampToEdge, Wrapping::Repeat);
        Ok(texture)
    }
}

/// `_getIESValues()`'s `height`: one texel per vertical sample.
const VERTICAL_SAMPLES: usize = 180;

/// The most candela values a file may declare, so a corrupt count is an error
/// and not an allocation.
const MAX_VALUES: usize = 1 << 22;

fn ies_error(reason: impl Into<String>) -> Error {
    Error::Ies {
        reason: reason.into(),
    }
}

/// `function IESLamp( text )`, as far as `_getIESValues()` reads it.
struct IesLamp {
    ver_angles: Vec<f64>,
    hor_angles: Vec<f64>,
    /// `candelaValues[ horizontal ][ vertical ]`, normalized.
    candela_values: Vec<Vec<f64>>,
}

impl IesLamp {
    fn parse(text: &str) -> Result<Self, Error> {
        let mut lines = text.lines();
        let tilt = lines
            .find(|line| line.contains("TILT"))
            .ok_or_else(|| ies_error("no TILT line"))?;

        let mut tokens = lines
            .flat_map(|line| line.split(|c: char| c.is_whitespace() || c == ','))
            .filter(|token| !token.is_empty());
        let mut number = || -> Result<f64, Error> {
            let token = tokens
                .next()
                .ok_or_else(|| ies_error("the file ends before its data does"))?;
            token
                .parse()
                .ok()
                .filter(|value: &f64| value.is_finite())
                .ok_or_else(|| ies_error(format!("{token:?} is not a number")))
        };
        let count = |value: f64| -> Result<usize, Error> {
            if value.fract() != 0.0 || !(1.0..=MAX_VALUES as f64).contains(&value) {
                return Err(ies_error(format!("{value} is not a usable count")));
            }
            Ok(value as usize)
        };

        // `readTilt()`: `lampToLumGeometry`, then `numAngles` angles and as
        // many factors, none of which upstream applies.
        if !tilt.contains("NONE") && tilt.contains("INCLUDE") {
            number()?;
            for _ in 0..2 * count(number()?)? {
                number()?;
            }
        }

        // `readLampValues()` and `readLampFactors()`: count, lumens,
        // multiplier, numVerAngles, numHorAngles, gonioType, units, width,
        // length, height; ballFactor, blpFactor, inputWatts.
        let mut header = [0.0; 13];
        for value in &mut header {
            *value = number()?;
        }
        let num_ver_angles = count(header[3])?;
        let num_hor_angles = count(header[4])?;
        if num_ver_angles.saturating_mul(num_hor_angles) > MAX_VALUES {
            return Err(ies_error(format!(
                "{num_ver_angles} by {num_hor_angles} candela values are too many"
            )));
        }

        let mut read = |count: usize| (0..count).map(|_| number()).collect::<Result<Vec<_>, _>>();
        let ver_angles = read(num_ver_angles)?;
        let mut hor_angles = read(num_hor_angles)?;
        let mut candela_values = (0..num_hor_angles)
            .map(|_| read(num_ver_angles))
            .collect::<Result<Vec<_>, _>>()?;

        // Calculate actual candela values.
        let factor = header[2] * header[10] * header[11];
        let mut max_val = -1.0_f64;
        for value in candela_values.iter_mut().flatten() {
            *value *= factor;
            max_val = max_val.max(*value);
        }

        // Shift the measured range to start at 0 so it can be mirrored across
        // the full cycle when sampling.
        let base_angle = hor_angles[0];
        for angle in &mut hor_angles {
            *angle -= base_angle;
        }

        // A range wider than a half cycle is asymmetric, so it wraps back
        // around to the first angle. Contrary to the standard some files skip
        // that final 360 entry because it repeats the first one.
        let end_angle = hor_angles[num_hor_angles - 1];
        if end_angle > 180.0 && end_angle < 360.0 {
            hor_angles.push(360.0);
            candela_values.push(candela_values[0].clone());
        }

        if max_val > 0.0 {
            for value in candela_values.iter_mut().flatten() {
                *value /= max_val;
            }
        }

        Ok(Self {
            ver_angles,
            hor_angles,
            candela_values,
        })
    }

    /// `_getIESValues()`, before the conversion to the texture's type.
    fn values(&self) -> Vec<f64> {
        let end_theta = self.hor_angles[self.hor_angles.len() - 1];
        // the horizontal angles cover 0 to 359 degrees
        let width = if self.hor_angles.len() == 1 { 1 } else { 360 };
        let mut data = Vec::with_capacity(width * VERTICAL_SAMPLES);
        for theta in 0..width {
            let mut sample_theta = theta as f64;
            // mirror the measured range around the cycle
            if end_theta != 0.0 && sample_theta > end_theta {
                sample_theta %= end_theta * 2.0;
                if sample_theta > end_theta {
                    sample_theta = end_theta * 2.0 - sample_theta;
                }
            }
            for phi in 0..VERTICAL_SAMPLES {
                // the vertical angles span [0, 180]
                let sample_phi = phi as f64 * 180.0 / (VERTICAL_SAMPLES - 1) as f64;
                data.push(self.interpolate_candela_values(sample_phi, sample_theta));
            }
        }
        data
    }

    /// `interpolateCandelaValues( phi, theta )`.
    fn interpolate_candela_values(&self, phi: f64, theta: f64) -> f64 {
        // The interval `value` falls in, or the last one: its index, start and
        // end. All zero for an axis of one angle.
        let interval = |angles: &[f64], value: f64| {
            (0..angles.len() - 1)
                .find(|&i| value < angles[i + 1] || i == angles.len() - 2)
                .map_or((0, 0.0, 0.0), |i| (i, angles[i], angles[i + 1]))
        };
        let (theta_index, start_theta, end_theta) = interval(&self.hor_angles, theta);
        let (phi_index, start_phi, end_phi) = interval(&self.ver_angles, phi);
        let delta_theta = end_theta - start_theta;
        let delta_phi = end_phi - start_phi;

        // Outside range
        if delta_phi == 0.0 {
            return 0.0;
        }

        let (t1, next_theta_index) = if delta_theta == 0.0 {
            (0.0, theta_index)
        } else {
            ((theta - start_theta) / delta_theta, theta_index + 1)
        };
        let t2 = (phi - start_phi) / delta_phi;

        let row = &self.candela_values[theta_index];
        let next_row = &self.candela_values[next_theta_index];
        let v1 = lerp(row[phi_index], next_row[phi_index], t1);
        let v2 = lerp(row[phi_index + 1], next_row[phi_index + 1], t1);
        lerp(v1, v2, t2)
    }
}
