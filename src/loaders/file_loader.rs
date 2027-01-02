//! Port of `three.js/src/loaders/FileLoader.js`, for the pages that call it
//! directly.
//!
//! Synchronous, as every loader here is (see [`crate::io`]), and always
//! `setResponseType( 'arraybuffer' )`: it returns the file's bytes.

use std::path::Path;
use std::rc::Rc;

use super::loader::LoaderSettings;
use crate::error::Error;

/// `new FileLoader().setResponseType( 'arraybuffer' )`.
#[derive(Debug, Clone, Default)]
pub struct FileLoader {
    pub(super) settings: LoaderSettings,
}

impl FileLoader {
    /// `new FileLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.load( url, onLoad )`: the bytes `onLoad` is called with.
    pub fn load<P: AsRef<Path>>(&self, path: P) -> Result<Vec<u8>, Error> {
        self.settings
            .load_with(path.as_ref(), |_, bytes| Ok(Rc::unwrap_or_clone(bytes)))
    }
}
