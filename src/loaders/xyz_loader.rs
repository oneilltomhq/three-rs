//! Port of `three.js/examples/jsm/loaders/XYZLoader.js`: a point per line,
//! `x y z` or `x y z r g b` with the colour in 0 to 255.
//!
//! As upstream, a line with any other number of values is skipped, a value
//! that is not a number is NaN, and a file that mixes the two kinds of line
//! gets a `color` attribute shorter than its `position`.

use std::path::Path;

use super::loader::{decode_text, LoaderSettings};
use super::obj_loader::{is_js_whitespace, parse_float, split_whitespace_runs};
use crate::core::{BufferAttribute, BufferGeometry};
use crate::error::Error;
use crate::math::{Color, ColorSpace};

/// `new XYZLoader()`.
#[derive(Debug, Clone, Default)]
pub struct XyzLoader {
    pub(super) settings: LoaderSettings,
}

impl XyzLoader {
    /// `new XYZLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.loadAsync( url )`, synchronously.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<BufferGeometry, Error> {
        self.settings.load_with(path.as_ref(), |_, bytes| {
            Ok(self.parse(&decode_text(&bytes)))
        })
    }

    /// `loader.parse( text )`, which nothing makes fail.
    pub fn parse(&self, text: &str) -> BufferGeometry {
        let mut vertices: Vec<f32> = Vec::new();
        let mut colors: Vec<f32> = Vec::new();

        for line in text.split('\n') {
            let line = line.trim_matches(is_js_whitespace);
            if line.starts_with('#') {
                continue; // skip comments
            }

            let values = split_whitespace_runs(line);
            if !matches!(values.len(), 3 | 6) {
                continue;
            }
            vertices.extend(values[..3].iter().map(|value| parse_float(value) as f32));
            if let [r, g, b] = values[3..] {
                let [r, g, b] = [r, g, b].map(|value| parse_float(value) / 255.0);
                let mut color = Color::default();
                color.set_rgb(r, g, b, ColorSpace::Srgb);
                colors.extend([color.r, color.g, color.b].map(|c| c as f32));
            }
        }

        let mut geometry = BufferGeometry::new();
        geometry.set_attribute("position", BufferAttribute::new(vertices, 3));
        if !colors.is_empty() {
            geometry.set_attribute("color", BufferAttribute::new(colors, 3));
        }
        geometry
    }
}
