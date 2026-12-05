//! Containment checks for remote-supplied, book-relative POSIX paths.
//!
//! Remote indexes and payloads name the paths sync writes to, so a hostile remote could otherwise
//! escape the book root with `../`, an absolute path or (on Windows) a drive prefix.

use std::path::{Component, Path, PathBuf};

/// True when `segment` is exactly one normal path component, i.e. joining it can only descend
/// one level. Empty, `.`, `..`, absolute and multi-component segments are rejected.
///
/// Uses [`Path::components`] so it is platform-correct: on Windows a `\`-bearing segment or a
/// `C:` drive prefix is rejected, while on Unix a backslash is a legal filename character.
pub fn is_containable_segment(segment: &str) -> bool {
    let mut components = Path::new(segment).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

/// Join a `/`-separated `relative` path under `root`, or `None` if any segment is not
/// containable (see [`is_containable_segment`]).
///
/// Strict by design: unlike the lenient segment-dropping in `SyncEngine::full`, a caller gets
/// `None` for `""`, `a//b`, a trailing `/`, `.`/`..` segments or an absolute path, so it can
/// report the bad path instead of writing somewhere the remote did not literally name.
pub fn contained_join(root: &Path, relative: &str) -> Option<PathBuf> {
    let mut joined = root.to_path_buf();
    for segment in relative.split('/') {
        if !is_containable_segment(segment) {
            return None;
        }
        joined.push(segment);
    }
    Some(joined)
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod tests;
