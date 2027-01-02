//! Port of `three.js/src/loaders/LoadingManager.js`.
//!
//! Loads here are synchronous ([`crate::io`]), which leaves three differences:
//!
//! * an item has ended by the time `load()` returns, so two loads in a row are
//!   two batches, each with its own `onStart` and `onLoad`, where on a page
//!   they overlap in one. What a file makes its loader read, such as an MTL
//!   file's textures, is still inside that file's batch. A caller that wants
//!   one batch around several loads opens an item of its own, as below;
//! * there is no request to abort, so no `abort()` and no `abortController`;
//! * `resolveURL()` does not normalize to NFC, which three does so that a URL
//!   is percent-encoded right. A path is not encoded, and a file whose name is
//!   not in NFC could not be opened under the normalized one.
//!
//! ```
//! use three_rs::loaders::LoadingManager;
//!
//! let manager = LoadingManager::new();
//! manager.set_on_load(|| println!("everything is loaded"));
//! manager.item_start("level 1");
//! // load() on any number of loaders that share the manager
//! manager.item_end("level 1");
//! ```

use std::cell::{Cell, RefCell};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::Loader;
use crate::textures::Texture;

type OnProgress = Rc<dyn Fn(&str, usize, usize)>;
type OnLoad = Rc<dyn Fn()>;
type OnError = Rc<dyn Fn(&str)>;
type UrlModifier = Rc<dyn Fn(&str) -> String>;

/// A loader [`LoadingManager::add_handler`] takes. Every `getHandler()` call
/// in three's loaders is for a texture.
pub type TextureHandler = Rc<dyn Loader<Output = Texture>>;

struct Handler {
    id: HandlerId,
    matches: Box<dyn Fn(&str) -> bool>,
    loader: TextureHandler,
}

/// What [`LoadingManager::remove_handler`] knows a handler by, where three
/// goes by the identity of the `RegExp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HandlerId(usize);

#[derive(Default)]
struct Inner {
    is_loading: Cell<bool>,
    items_loaded: Cell<usize>,
    items_total: Cell<usize>,
    url_modifier: RefCell<Option<UrlModifier>>,
    handlers: RefCell<Vec<Handler>>,
    next_handler: Cell<usize>,
    on_start: RefCell<Option<OnProgress>>,
    on_load: RefCell<Option<OnLoad>>,
    on_progress: RefCell<Option<OnProgress>>,
    on_error: RefCell<Option<OnError>>,
}

/// `new LoadingManager()`: counts the files its loaders read and says when
/// each starts, ends and fails. A handle: a clone is the same manager.
///
/// The callbacks are `Fn`, because one may load something itself and so be
/// called again before it returns.
#[derive(Clone, Default)]
pub struct LoadingManager(Rc<Inner>);

impl fmt::Debug for LoadingManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadingManager")
            .field("items_loaded", &self.0.items_loaded.get())
            .field("items_total", &self.0.items_total.get())
            .finish_non_exhaustive()
    }
}

/// Two handles are equal when they are the same manager.
impl PartialEq for LoadingManager {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// `DefaultLoadingManager`: the manager of every loader that is not given one.
pub fn default_loading_manager() -> LoadingManager {
    thread_local! {
        static DEFAULT: LoadingManager = LoadingManager::new();
    }
    DEFAULT.with(LoadingManager::clone)
}

impl LoadingManager {
    /// `new LoadingManager()`, with no callbacks set. A new manager, not
    /// [`default_loading_manager`].
    pub fn new() -> Self {
        Self::default()
    }

    /// `manager.onStart = callback`: the first item of a batch has started.
    /// Called with its URL and the items loaded and started so far.
    pub fn set_on_start(&self, callback: impl Fn(&str, usize, usize) + 'static) {
        *self.0.on_start.borrow_mut() = Some(Rc::new(callback));
    }

    /// `manager.onLoad = callback`: every item started has ended.
    pub fn set_on_load(&self, callback: impl Fn() + 'static) {
        *self.0.on_load.borrow_mut() = Some(Rc::new(callback));
    }

    /// `manager.onProgress = callback`: an item has ended, well or not. Called
    /// with its URL and the items loaded and started so far.
    pub fn set_on_progress(&self, callback: impl Fn(&str, usize, usize) + 'static) {
        *self.0.on_progress.borrow_mut() = Some(Rc::new(callback));
    }

    /// `manager.onError = callback`: the item with this URL failed. The error
    /// itself is what `load()` returns.
    pub fn set_on_error(&self, callback: impl Fn(&str) + 'static) {
        *self.0.on_error.borrow_mut() = Some(Rc::new(callback));
    }

    /// `manager.itemStart( url )`.
    pub fn item_start(&self, url: &str) {
        let inner = &self.0;
        inner.items_total.set(inner.items_total.get() + 1);
        if !inner.is_loading.get() {
            let on_start = inner.on_start.borrow().clone();
            if let Some(on_start) = on_start {
                on_start(url, inner.items_loaded.get(), inner.items_total.get());
            }
        }
        inner.is_loading.set(true);
    }

    /// `manager.itemEnd( url )`.
    pub fn item_end(&self, url: &str) {
        let inner = &self.0;
        inner.items_loaded.set(inner.items_loaded.get() + 1);
        let on_progress = inner.on_progress.borrow().clone();
        if let Some(on_progress) = on_progress {
            on_progress(url, inner.items_loaded.get(), inner.items_total.get());
        }
        if inner.items_loaded.get() == inner.items_total.get() {
            inner.is_loading.set(false);
            let on_load = inner.on_load.borrow().clone();
            if let Some(on_load) = on_load {
                on_load();
            }
        }
    }

    /// `manager.itemError( url )`.
    pub fn item_error(&self, url: &str) {
        let on_error = self.0.on_error.borrow().clone();
        if let Some(on_error) = on_error {
            on_error(url);
        }
    }

    /// `manager.resolveURL( url )`: `url` through the
    /// [URL modifier](Self::set_url_modifier), when there is one.
    pub fn resolve_url(&self, url: &str) -> String {
        let modifier = self.0.url_modifier.borrow().clone();
        modifier.map_or_else(|| url.to_string(), |modifier| modifier(url))
    }

    /// [`resolve_url`](Self::resolve_url) for a path, which is left as it is
    /// when there is no modifier or it is not UTF-8.
    pub(super) fn resolve_path(&self, path: PathBuf) -> PathBuf {
        let modified = self.0.url_modifier.borrow().is_some();
        match path.to_str() {
            Some(url) if modified => self.resolve_url(url).into(),
            _ => path,
        }
    }

    /// `manager.setURLModifier( transform )`: called with the path of each
    /// file about to be read, and returns the one to read instead.
    pub fn set_url_modifier(&self, transform: impl Fn(&str) -> String + 'static) -> &Self {
        *self.0.url_modifier.borrow_mut() = Some(Rc::new(transform));
        self
    }

    /// `manager.setURLModifier( undefined )`.
    pub fn clear_url_modifier(&self) -> &Self {
        *self.0.url_modifier.borrow_mut() = None;
        self
    }

    /// `manager.addHandler( regex, loader )`: the loader for the textures
    /// whose path `matches`, such as `|file| file.ends_with( ".hdr" )`.
    pub fn add_handler(
        &self,
        matches: impl Fn(&str) -> bool + 'static,
        loader: impl Loader<Output = Texture> + 'static,
    ) -> HandlerId {
        let id = HandlerId(self.0.next_handler.get());
        self.0.next_handler.set(id.0 + 1);
        self.0.handlers.borrow_mut().push(Handler {
            id,
            matches: Box::new(matches),
            loader: Rc::new(loader),
        });
        id
    }

    /// `manager.removeHandler( regex )`. `id` is from this manager's own
    /// [`add_handler`](Self::add_handler).
    pub fn remove_handler(&self, id: HandlerId) -> &Self {
        self.0
            .handlers
            .borrow_mut()
            .retain(|handler| handler.id != id);
        self
    }

    /// `manager.getHandler( file )`: the first handler added that matches.
    pub fn get_handler(&self, file: &str) -> Option<TextureHandler> {
        self.0
            .handlers
            .borrow()
            .iter()
            .find(|handler| (handler.matches)(file))
            .map(|handler| handler.loader.clone())
    }

    /// `manager.getHandler( file ) ?? new TextureLoader( manager )`, and the
    /// load: how a loader reads a texture its file names.
    pub(super) fn load_texture(&self, path: &Path) -> Result<Texture, crate::Error> {
        match self.get_handler(&path.to_string_lossy()) {
            Some(loader) => loader.load(path),
            None => super::TextureLoader::with_manager(self.clone()).load(path),
        }
    }
}
