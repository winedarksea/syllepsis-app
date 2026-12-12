//! Turn the string a webview file pick returned into a local file path the commands can read.
//!
//! Desktop dialogs return filesystem paths; those pass through untouched. Android's pickers (the
//! system photo picker, DocumentsUI) return `content://` URIs instead. The dialog plugin cannot
//! map those to a path, so it emits no fs-scope event and `std::fs` cannot open them. For those,
//! the content is streamed through the fs plugin's ContentResolver bridge into a private copy
//! under the app cache dir, and the command reads the copy instead of the URI.
//!
//! Consent: Android lets this app read a picker URI only because the user picked it (the picker
//! grants this app temporary access to that one URI), so the copy carries the same consent as a
//! desktop dialog pick and is recorded in [`PickedFileAllowlist`]. A URI the user did not pick
//! fails to open unless its provider is world-readable, with one exception: this app's own
//! FileProvider always lets this app in, so URIs on the app's own authority are refused (an
//! injected script must not reach cache or external-storage files through it).
//!
//! Each copy lives in its own folder and is deleted when the command drops the
//! [`LocalPickedFile`]; the whole copies folder is also cleared at startup in case the app died
//! mid-command. Commands re-localize the URI each time (the pack flow previews and later imports
//! the same URI), so no copy needs to outlive its command.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, Runtime};

use crate::commands::picked_file_display_name::{
    display_name_is_the_uri_id, picked_image_copy_stem,
};
use crate::commands::text_import::PickedFileAllowlist;

const CONTENT_URI_SCHEME_PREFIX: &str = "content://";
/// Subfolder of the app cache dir holding in-flight copies; owned entirely by this module.
const PICKED_FILE_COPIES_DIRECTORY_NAME: &str = "picked-file-copies";
/// Picker URIs carry no file name. Image copies take the provider's display name (see
/// `picked_file_display_name`), because their stem becomes the imported picture's title;
/// document readers ignore names, so those copies get a neutral one.
const PICKED_DOCUMENT_COPY_FILE_NAME: &str = "picked-file";
/// Covers every raster signature below and a typical SVG prolog before `<svg`.
const IMAGE_SNIFF_PREFIX_LENGTH: usize = 512;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = b"\xFF\xD8\xFF";
const GIF87A_SIGNATURE: &[u8] = b"GIF87a";
const GIF89A_SIGNATURE: &[u8] = b"GIF89a";
const RIFF_CONTAINER_SIGNATURE: &[u8] = b"RIFF";
const WEBP_FORM_TYPE: &[u8] = b"WEBP";
/// The RIFF form type follows the 4-byte tag and 4-byte chunk size.
const RIFF_FORM_TYPE_OFFSET: usize = 8;
const SVG_ROOT_ELEMENT_OPENING: &[u8] = b"<svg";

/// What the command does with the file, which decides the copy's name. Core's image import
/// detects the format from the bytes, so the sniffed extension only makes the stored
/// `original_filename` look like a real file name; pack, text and theme readers ignore names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickedFileConsumer {
    Image,
    Document,
}

/// A readable local path for a picked file. A temporary copy is deleted on drop, so keep this
/// alive until the command has finished reading `path()`.
#[derive(Debug)]
pub struct LocalPickedFile {
    local_path: String,
    temporary_copy_directory: Option<PathBuf>,
}

impl LocalPickedFile {
    pub fn path(&self) -> &str {
        &self.local_path
    }

    fn passed_through(picked: &str) -> Self {
        Self {
            local_path: picked.to_string(),
            temporary_copy_directory: None,
        }
    }
}

impl Drop for LocalPickedFile {
    fn drop(&mut self) {
        let Some(copy_directory) = &self.temporary_copy_directory else {
            return;
        };
        if let Err(error) = fs::remove_dir_all(copy_directory) {
            if error.kind() != io::ErrorKind::NotFound {
                tracing::warn!(
                    "could not remove picked-file copy {}: {error}",
                    copy_directory.display()
                );
            }
        }
    }
}

/// Resolve the string a file dialog returned to a local path. Ordinary paths pass through
/// unchanged; a `content://` URI is copied into the cache (Android only) and the copy recorded
/// as picked. Any allowlist check the command already does should run on the returned path.
pub fn localize_picked_file<R: Runtime>(
    app: &AppHandle<R>,
    picked_files: &PickedFileAllowlist,
    picked: &str,
    consumer: PickedFileConsumer,
) -> Result<LocalPickedFile, String> {
    localize_picked_file_with(
        picked,
        &app.config().identifier,
        picked_files,
        consumer,
        |content_uri| open_content_uri_for_reading(app, content_uri),
        |content_uri| look_up_content_uri_display_name(app, content_uri),
        || picked_file_copies_root(app),
    )
}

/// [`localize_picked_file`] with the platform pieces (opening the URI, looking up its display
/// name, locating the cache) injected, so the whole flow is testable on desktop. The name lookup
/// runs only for image copies and returns `None` on any failure: a missing name costs only the
/// title, so it must never fail the import.
pub(crate) fn localize_picked_file_with<ContentSource: Read>(
    picked: &str,
    app_identifier: &str,
    picked_files: &PickedFileAllowlist,
    consumer: PickedFileConsumer,
    open_content_uri: impl FnOnce(&str) -> io::Result<ContentSource>,
    look_up_display_name: impl FnOnce(&str) -> Option<String>,
    locate_copies_root: impl FnOnce() -> Result<PathBuf, String>,
) -> Result<LocalPickedFile, String> {
    if !is_content_uri(picked) {
        return Ok(LocalPickedFile::passed_through(picked));
    }
    refuse_own_app_content_uri(picked, app_identifier)?;
    let source =
        open_content_uri(picked).map_err(|error| format!("open picked file {picked}: {error}"))?;
    let display_name = match consumer {
        PickedFileConsumer::Image => look_up_display_name(picked)
            .filter(|display_name| !display_name_is_the_uri_id(display_name, picked)),
        PickedFileConsumer::Document => None,
    };
    let copies_root = locate_copies_root()?;
    let local_copy =
        copy_picked_stream_into_cache(source, &copies_root, consumer, display_name.as_deref())
            .map_err(|error| format!("copy picked file {picked}: {error}"))?;
    picked_files.record_picked_path(Path::new(local_copy.path()));
    Ok(local_copy)
}

/// Delete copies a previous run left behind (the app died before a command dropped one).
pub fn clear_stale_picked_file_copies<R: Runtime>(app: &AppHandle<R>) {
    let Ok(copies_root) = picked_file_copies_root(app) else {
        return;
    };
    if let Err(error) = remove_picked_file_copies_directory(&copies_root) {
        tracing::warn!(
            "could not clear picked-file copies {}: {error}",
            copies_root.display()
        );
    }
}

fn picked_file_copies_root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    app.path()
        .app_cache_dir()
        .map(|cache_dir| cache_dir.join(PICKED_FILE_COPIES_DIRECTORY_NAME))
        .map_err(|error| format!("resolve app cache dir: {error}"))
}

#[cfg(target_os = "android")]
fn open_content_uri_for_reading<R: Runtime>(
    app: &AppHandle<R>,
    content_uri: &str,
) -> io::Result<fs::File> {
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    let file_path: FilePath = match content_uri.parse() {
        Ok(file_path) => file_path,
        Err(never) => match never {},
    };
    let mut read_only = OpenOptions::new();
    read_only.read(true);
    app.fs().open(file_path, read_only)
}

#[cfg(target_os = "android")]
fn look_up_content_uri_display_name<R: Runtime>(
    app: &AppHandle<R>,
    content_uri: &str,
) -> Option<String> {
    use tauri_plugin_syllepsis_android::PickedFileExt;

    match app.picked_file_metadata().display_name(content_uri) {
        Ok(display_name) => display_name,
        Err(error) => {
            tracing::warn!("{error}; naming the copy neutrally");
            None
        }
    }
}

/// Desktop never localizes a content URI (opening one fails first), so there is no name to read.
#[cfg(not(target_os = "android"))]
fn look_up_content_uri_display_name<R: Runtime>(
    _app: &AppHandle<R>,
    _content_uri: &str,
) -> Option<String> {
    None
}

/// Desktop dialogs never return content URIs, so one arriving here did not come from a pick.
#[cfg(not(target_os = "android"))]
fn open_content_uri_for_reading<R: Runtime>(
    _app: &AppHandle<R>,
    _content_uri: &str,
) -> io::Result<fs::File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "content:// URIs are only readable on Android",
    ))
}

pub(crate) fn is_content_uri(picked: &str) -> bool {
    picked.starts_with(CONTENT_URI_SCHEME_PREFIX)
}

/// The provider name Android would resolve for `content://<authority>/<path>`, or `None` when
/// the authority is percent-encoded. Android decodes the authority (`%2E` is `.`) and drops a
/// `<userId>@` prefix before looking up the provider, so comparing the raw text would let
/// `content://0@<identifier>.fileprovider/...` or `content://<identifier>%2Efileprovider/...`
/// reach this app's own provider. Real picker authorities are never encoded.
fn provider_name_of_content_uri(content_uri: &str) -> Option<String> {
    let after_scheme = content_uri
        .strip_prefix(CONTENT_URI_SCHEME_PREFIX)
        .unwrap_or(content_uri);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    if authority.contains('%') {
        return None;
    }
    let without_user = authority.rsplit('@').next().unwrap_or_default();
    let without_port = without_user.split(':').next().unwrap_or_default();
    Some(without_port.to_ascii_lowercase())
}

/// Refuse URIs served by this app's own providers (authorities are `<identifier>` or
/// `<identifier>.<suffix>`, e.g. the Tauri template's `<identifier>.fileprovider`), and any URI
/// whose provider cannot be read reliably.
pub(crate) fn refuse_own_app_content_uri(
    content_uri: &str,
    app_identifier: &str,
) -> Result<(), String> {
    let app_identifier = app_identifier.to_ascii_lowercase();
    let served_by_this_app = match provider_name_of_content_uri(content_uri) {
        None => true,
        Some(provider) => {
            provider == app_identifier
                || provider
                    .strip_prefix(app_identifier.as_str())
                    .is_some_and(|suffix| suffix.starts_with('.'))
        }
    };
    if served_by_this_app {
        Err(format!(
            "refusing to access {content_uri}: it is served by this app"
        ))
    } else {
        Ok(())
    }
}

/// Stream `source` into a fresh folder under `copies_root`. Only a short prefix is buffered (to
/// name image copies), so large files are never held in memory. `display_name` is the
/// provider's unsanitized name, if any.
pub(crate) fn copy_picked_stream_into_cache(
    mut source: impl Read,
    copies_root: &Path,
    consumer: PickedFileConsumer,
    display_name: Option<&str>,
) -> io::Result<LocalPickedFile> {
    let mut prefix = Vec::with_capacity(IMAGE_SNIFF_PREFIX_LENGTH);
    source
        .by_ref()
        .take(IMAGE_SNIFF_PREFIX_LENGTH as u64)
        .read_to_end(&mut prefix)?;

    let copy_directory = copies_root.join(ulid::Ulid::new().to_string().to_lowercase());
    fs::create_dir_all(&copy_directory)?;
    let copy_path = copy_directory.join(picked_copy_file_name(consumer, &prefix, display_name));
    // Built before writing so a failed copy is removed by `Drop`.
    let local_copy = LocalPickedFile {
        local_path: copy_path
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "cache path is not UTF-8"))?
            .to_string(),
        temporary_copy_directory: Some(copy_directory),
    };
    let mut destination = fs::File::create(&copy_path)?;
    destination.write_all(&prefix)?;
    io::copy(&mut source, &mut destination)?;
    destination.flush()?;
    Ok(local_copy)
}

/// Image copies keep the sanitized display-name stem with the sniffed extension, so the bytes,
/// not the provider's claimed extension, decide what the copy says it is.
pub(crate) fn picked_copy_file_name(
    consumer: PickedFileConsumer,
    prefix: &[u8],
    display_name: Option<&str>,
) -> String {
    match consumer {
        PickedFileConsumer::Image => {
            let stem = picked_image_copy_stem(display_name);
            match sniff_image_extension(prefix) {
                Some(extension) => format!("{stem}.{extension}"),
                None => stem,
            }
        }
        PickedFileConsumer::Document => PICKED_DOCUMENT_COPY_FILE_NAME.to_string(),
    }
}

/// Extension for the formats core's image import accepts; `None` leaves the copy without one
/// (core still sniffs the bytes and rejects unsupported data with its own message).
pub(crate) fn sniff_image_extension(prefix: &[u8]) -> Option<&'static str> {
    let is_webp = prefix.starts_with(RIFF_CONTAINER_SIGNATURE)
        && prefix.get(RIFF_FORM_TYPE_OFFSET..RIFF_FORM_TYPE_OFFSET + WEBP_FORM_TYPE.len())
            == Some(WEBP_FORM_TYPE);
    if prefix.starts_with(PNG_SIGNATURE) {
        Some("png")
    } else if prefix.starts_with(JPEG_SIGNATURE) {
        Some("jpg")
    } else if prefix.starts_with(GIF87A_SIGNATURE) || prefix.starts_with(GIF89A_SIGNATURE) {
        Some("gif")
    } else if is_webp {
        Some("webp")
    } else if prefix
        .windows(SVG_ROOT_ELEMENT_OPENING.len())
        .any(|window| window == SVG_ROOT_ELEMENT_OPENING)
    {
        Some("svg")
    } else {
        None
    }
}

pub(crate) fn remove_picked_file_copies_directory(copies_root: &Path) -> io::Result<()> {
    match fs::remove_dir_all(copies_root) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
#[path = "picked_file_localizer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "picked_file_localizer_naming_tests.rs"]
mod naming_tests;
