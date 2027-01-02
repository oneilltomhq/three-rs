//! Port of `three.js/src/loaders/Cache.js`.
//!
//! What is cached is a file's bytes, for every loader: three also caches
//! decoded images under an `image:` key, and here the decode is each loader's
//! own work on the bytes. The keys are three's, `file:` and the resolved path.
//!
//! One cache per thread, as nothing a loader makes leaves its thread
//! (`docs/api.md`, decision 1).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static FILES: RefCell<HashMap<String, Rc<Vec<u8>>>> = RefCell::new(HashMap::new());
}

/// `Cache`: the bytes of the files the loaders have read, off until
/// [`set_enabled`](Self::set_enabled). It has no instances, as three's is one
/// object.
///
/// ```
/// use three_rs::loaders::Cache;
///
/// Cache::set_enabled(true);
/// Cache::add("file:a.txt", b"text".to_vec());
/// assert_eq!(**Cache::get("file:a.txt").unwrap(), *b"text");
/// Cache::clear();
/// assert!(Cache::get("file:a.txt").is_none());
/// ```
#[derive(Debug)]
pub enum Cache {}

impl Cache {
    /// `Cache.enabled`, false by default.
    pub fn enabled() -> bool {
        ENABLED.get()
    }

    /// `Cache.enabled = enabled`. Turning it off keeps what it holds.
    pub fn set_enabled(enabled: bool) {
        ENABLED.set(enabled);
    }

    /// `Cache.add( key, file )`: nothing while the cache is off, or for a
    /// `blob:` URL.
    pub fn add(key: &str, file: impl Into<Rc<Vec<u8>>>) {
        if !Self::enabled() || is_blob_url(key) {
            return;
        }
        FILES.with_borrow_mut(|files| files.insert(key.to_string(), file.into()));
    }

    /// `Cache.get( key )`: `None` while the cache is off.
    pub fn get(key: &str) -> Option<Rc<Vec<u8>>> {
        if !Self::enabled() || is_blob_url(key) {
            return None;
        }
        FILES.with_borrow(|files| files.get(key).cloned())
    }

    /// `Cache.remove( key )`.
    pub fn remove(key: &str) {
        FILES.with_borrow_mut(|files| files.remove(key));
    }

    /// `Cache.clear()`.
    pub fn clear() {
        FILES.with_borrow_mut(HashMap::clear);
    }
}

/// `isBlobURL( key )`: whether what follows the key's type is a `blob:` URL.
fn is_blob_url(key: &str) -> bool {
    let url = key.split_once(':').map_or(key, |(_, url)| url);
    url.get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("blob:"))
}
