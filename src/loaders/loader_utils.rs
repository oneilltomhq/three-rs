//! Port of `three.js/src/loaders/LoaderUtils.js`.
//!
//! The loaders here take paths and join them as paths do; these are three's
//! string functions, for a caller that has URLs.

/// `LoaderUtils.extractUrlBase( url )`: everything up to and including the
/// last `/`, or `./` when there is none.
pub fn extract_url_base(url: &str) -> &str {
    url.rfind('/').map_or("./", |index| &url[..=index])
}

/// `LoaderUtils.resolveURL( url, path )`: an absolute, `data:` or `blob:` URL
/// as it is, a host-relative one against `path`'s host, anything else appended
/// to `path`, and an empty one empty.
pub fn resolve_url(url: &str, path: &str) -> String {
    if url.is_empty() {
        return String::new();
    }

    let mut path = path;
    // Host Relative URL
    if url.starts_with('/') {
        if let Some(authority) = http_authority(path) {
            // `/(^https?:\/\/[^\/]+).*/i` needs a host to match.
            let host = path[authority..]
                .find('/')
                .unwrap_or(path.len() - authority);
            if host > 0 {
                path = &path[..authority + host];
            }
        }
    }

    // Absolute URL http://,https://,//
    if url.starts_with("//") || http_authority(url).is_some() {
        return url.to_string();
    }

    // `.` stops at a line terminator, so a URI holding one is not matched.
    let one_line = !url.contains(['\n', '\r', '\u{2028}', '\u{2029}']);
    // Data URI
    if one_line && has_scheme(url, "data:") && url.contains(',') {
        return url.to_string();
    }
    // Blob URL
    if one_line && has_scheme(url, "blob:") {
        return url.to_string();
    }

    // Relative URL
    format!("{path}{url}")
}

fn has_scheme(url: &str, scheme: &str) -> bool {
    url.get(..scheme.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
}

/// Where the host starts in an `http://` or `https://` URL.
fn http_authority(url: &str) -> Option<usize> {
    ["http://", "https://"]
        .into_iter()
        .find(|scheme| has_scheme(url, scheme))
        .map(str::len)
}
