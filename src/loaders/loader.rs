//! Port of `three.js/src/loaders/Loader.js`.
//!
//! [`Loader`] is what every loader that turns one file into one thing has in
//! common; [`LoaderSettings`] holds the base class's fields. Left out:
//!
//! * `crossOrigin`, `withCredentials`, `requestHeader`, `priority` and
//!   `cache`, which configure an HTTP request. The loaders read files, so
//!   there is nothing for them to do (`docs/api.md`, decision 7: a setting
//!   the port does not read is a compile error, not a silence);
//! * `abort()`: a load has finished by the time anything else runs;
//! * `loadAsync()`: `load()` returns what it would resolve to.
//!
//! `CubeTextureLoader` and `HdrCubeTextureLoader` take six files, so they are
//! not a [`Loader`], but do take a manager. `GltfLoader` is associated
//! functions with nothing to configure, and takes none.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::{default_loading_manager, Cache, LoadingManager};
use crate::error::Error;

/// `Loader.DEFAULT_MATERIAL_NAME`.
pub const DEFAULT_MATERIAL_NAME: &str = "__DEFAULT";

/// The fields `Loader`'s constructor sets, as far as a file has a use for
/// them.
#[derive(Debug, Clone)]
pub struct LoaderSettings {
    /// `loader.manager`, by default [`default_loading_manager`].
    pub manager: LoadingManager,
    /// `loader.path`: the directory the loaded path is relative to. Joined as
    /// a path, so it needs no trailing `/` and an absolute path ignores it.
    pub path: PathBuf,
    /// `loader.resourcePath`: the directory of the files the loaded file
    /// names, such as its textures. Empty is the loaded file's own.
    pub resource_path: PathBuf,
}

impl Default for LoaderSettings {
    fn default() -> Self {
        Self {
            manager: default_loading_manager(),
            path: PathBuf::new(),
            resource_path: PathBuf::new(),
        }
    }
}

impl LoaderSettings {
    /// What every loader's `load()` does around its `parse()`: resolves `url`
    /// against [`path`](Self::path) and the manager's URL modifier, reads the
    /// file through the [`Cache`], hands `parse` the resolved path and the
    /// bytes, and tells the manager when that starts, fails and ends.
    pub fn load_with<T>(
        &self,
        url: &Path,
        parse: impl FnOnce(&Path, Rc<Vec<u8>>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let path = self.manager.resolve_path(self.path.join(url));
        let item = path.to_string_lossy();
        self.manager.item_start(&item);
        let result = read(&path).and_then(|bytes| parse(&path, bytes));
        if result.is_err() {
            self.manager.item_error(&item);
        }
        self.manager.item_end(&item);
        result
    }
}

/// The file's bytes, from the [`Cache`] when it is on and has them.
fn read(path: &Path) -> Result<Rc<Vec<u8>>, Error> {
    let key = path
        .to_str()
        .filter(|_| Cache::enabled())
        .map(|path| format!("file:{path}"));
    if let Some(bytes) = key.as_deref().and_then(Cache::get) {
        return Ok(bytes);
    }
    let bytes = Rc::new(crate::io::read(path)?);
    if let Some(key) = key {
        Cache::add(&key, bytes.clone());
    }
    Ok(bytes)
}

/// `response.text()`: UTF-8 with the byte order mark dropped and anything
/// malformed replaced.
pub(super) fn decode_text(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(without_bom(bytes))
}

fn without_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)
}

/// A file that is one JSON document. `path` is for the error.
pub(super) fn parse_json(path: &Path, bytes: &[u8]) -> Result<serde_json::Value, Error> {
    serde_json::from_slice(without_bom(bytes)).map_err(|source| Error::Json {
        path: Some(path.to_path_buf()),
        source,
    })
}

/// `Loader`: a type that turns one file into one [`Output`](Self::Output).
///
/// ```no_run
/// use three_rs::loaders::{Loader, LoadingManager, StlLoader};
///
/// let manager = LoadingManager::new();
/// manager.set_on_error(|url| eprintln!("cannot load {url}"));
/// let mut loader = StlLoader::with_manager(manager);
/// let stl = loader.set_path("models/stl").load("slotted_disk.stl")?;
/// # Ok::<(), three_rs::Error>(())
/// ```
///
/// A loader's own `load()` takes anything that is a path; the trait's takes a
/// `&Path`, so that `dyn Loader` exists for [`LoadingManager::add_handler`].
pub trait Loader {
    /// What [`load`](Self::load) makes: three's `onLoad` argument.
    type Output;

    /// The base class's fields.
    fn settings(&self) -> &LoaderSettings;

    /// The base class's fields, to change.
    fn settings_mut(&mut self) -> &mut LoaderSettings;

    /// `loader.load( url )`, synchronously.
    fn load(&self, url: &Path) -> Result<Self::Output, Error>;

    /// `new Loader( manager )`.
    fn with_manager(manager: LoadingManager) -> Self
    where
        Self: Sized + Default,
    {
        let mut loader = Self::default();
        loader.settings_mut().manager = manager;
        loader
    }

    /// `loader.manager = manager`.
    fn set_manager(&mut self, manager: LoadingManager) -> &mut Self
    where
        Self: Sized,
    {
        self.settings_mut().manager = manager;
        self
    }

    /// `loader.setPath( path )`: see [`LoaderSettings::path`].
    fn set_path(&mut self, path: impl AsRef<Path>) -> &mut Self
    where
        Self: Sized,
    {
        self.settings_mut().path = path.as_ref().to_path_buf();
        self
    }

    /// `loader.setResourcePath( path )`: see
    /// [`LoaderSettings::resource_path`]. For the loaders whose files name
    /// others.
    fn set_resource_path(&mut self, path: impl AsRef<Path>) -> &mut Self
    where
        Self: Sized,
    {
        self.settings_mut().resource_path = path.as_ref().to_path_buf();
        self
    }
}

/// `class X extends Loader`, for a type with a `settings` field and a `load()`
/// of its own.
macro_rules! impl_loader {
    ($($loader:ident => $output:ty,)*) => {$(
        impl Loader for $loader {
            type Output = $output;

            fn settings(&self) -> &LoaderSettings {
                &self.settings
            }

            fn settings_mut(&mut self) -> &mut LoaderSettings {
                &mut self.settings
            }

            fn load(&self, url: &Path) -> Result<$output, Error> {
                // The type's own `load`, which method lookup prefers.
                $loader::load(self, url)
            }
        }
    )*};
}

mod implementations {
    use super::{Error, Loader, LoaderSettings, Path};
    use crate::core::{BufferGeometry, ObjectRef};
    use crate::loaders::*;
    use crate::textures::Texture;

    impl_loader! {
        BufferGeometryLoader => BufferGeometry,
        ExrLoader => Texture,
        FbxLoader => ObjectRef,
        FileLoader => Vec<u8>,
        FontLoader => Font,
        GcodeLoader => ObjectRef,
        HdrLoader => Texture,
        IesLoader => Texture,
        Ktx2Loader => Ktx2Texture,
        Lut3dlLoader => Lut3dl,
        LutCubeLoader => LutCube,
        LutImageLoader => LutImage,
        MtlLoader => MaterialCreator,
        ObjLoader => Obj,
        PcdLoader => ObjectRef,
        PlyLoader => BufferGeometry,
        StlLoader => Stl,
        SvgLoader => SvgData,
        TextureLoader => Texture,
        UltraHdrLoader => Texture,
        VtkLoader => BufferGeometry,
        XyzLoader => BufferGeometry,
    }
}

/// `ObjectLoader` had a `resource_path` of its own first, so that is the one
/// its `set_resource_path` sets.
impl Loader for super::ObjectLoader {
    type Output = crate::core::ObjectRef;

    fn settings(&self) -> &LoaderSettings {
        &self.settings
    }

    fn settings_mut(&mut self) -> &mut LoaderSettings {
        &mut self.settings
    }

    fn load(&self, url: &Path) -> Result<Self::Output, Error> {
        // The type's own `load`, which method lookup prefers.
        Self::load(self, url)
    }

    fn set_resource_path(&mut self, path: impl AsRef<Path>) -> &mut Self {
        let path = path.as_ref();
        self.resource_path = (!path.as_os_str().is_empty()).then(|| path.to_path_buf());
        self
    }
}
