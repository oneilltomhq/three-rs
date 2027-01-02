//! Port of `three.js/src/loaders/CubeTextureLoader.js` (+ the image decode
//! that `ImageLoader` gets from the browser).
//!
//! The page's load is asynchronous, but the harness fires its single RAF only
//! once the network is idle, so the faces are always present for the graded
//! frame; here they are decoded synchronously.

use std::path::Path;

use super::loader::LoaderSettings;
use super::texture_loader::decode_image;
use super::LoadingManager;
use crate::error::Error;
use crate::math::ColorSpace;
use crate::textures::{CubeTexture, Image};

/// three.js' `CubeTextureLoader`.
#[derive(Debug, Clone, Default)]
pub struct CubeTextureLoader {
    pub(super) settings: LoaderSettings,
}

impl CubeTextureLoader {
    /// A loader with an empty [`path`](Self::set_path).
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.manager = manager`: each face is an item of it.
    pub fn set_manager(mut self, manager: LoadingManager) -> Self {
        self.settings.manager = manager;
        self
    }

    /// `loader.setPath( path )`.
    pub fn set_path<P: AsRef<Path>>(mut self, path: P) -> Self {
        self.settings.path = path.as_ref().to_path_buf();
        self
    }

    /// `new CubeTextureLoader().load( urls )` — the loader sets
    /// `texture.colorSpace = SRGBColorSpace`.
    pub fn load<P: AsRef<Path>>(&self, urls: [P; 6]) -> Result<CubeTexture, Error> {
        let images = self.load_faces(&urls)?;
        let texture = CubeTexture::new(images);
        texture.set_color_space(ColorSpace::Srgb);
        Ok(texture)
    }

    /// The six decoded faces on their own — what a hand-authored mip level of
    /// a [`CubeTexture`] is made of. On the page each level is a whole
    /// `CubeTexture` and only its `images` is ever read, so the port skips the
    /// texture and keeps the faces.
    pub fn load_images<P: AsRef<Path>>(&self, urls: [P; 6]) -> Result<Vec<Image>, Error> {
        self.load_faces(&urls)
    }

    /// What the browser hands `copyExternalImageToTexture`: 8-bit RGBA, top-down,
    /// opaque where the source has no alpha channel.
    ///
    /// The decoder is picked by the file's magic and not by its extension, as it
    /// is in the browser: `webgpu_materials_basic`'s six faces are PNG,
    /// `webgpu_pmrem_scene`'s are JPEG, and both reach
    /// [`decode_image`].
    fn load_faces<P: AsRef<Path>>(&self, urls: &[P; 6]) -> Result<Vec<Image>, Error> {
        urls.iter()
            .map(|url| {
                self.settings
                    .load_with(url.as_ref(), |path, bytes| decode_image(path, &bytes))
            })
            .collect()
    }
}
