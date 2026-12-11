//! Validated image ingestion shared by inline Markdown images, Picture/Drawing objects, and worlds.

use std::path::{Path, PathBuf};

use image::ImageReader;
use serde::{Deserialize, Serialize};

use crate::app::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::model::{AssetMetadata, Note, ObjectType};
use crate::storage::{write_atomic, Book, NoteStore};
use crate::sync::{assign_asset_uuid, AssetRegistry};

mod asset_references;
mod orphan_sweep;
mod svg_inspection;

#[cfg(test)]
use orphan_sweep::delete_orphaned_assets_as_of;
pub use orphan_sweep::{delete_orphaned_assets, OrphanAssetSweep};
use svg_inspection::inspect_svg;
#[cfg(test)]
use svg_inspection::is_allowed_syllepsis_href;

const ASSETS_DIRECTORY: &str = "assets";
const SUPPORTED_RASTER_EXTENSIONS: &[&str] = &["png", "jpg", "gif", "webp"];

#[derive(Debug, Clone, PartialEq, Eq)]
struct InspectedImage {
    object_type: ObjectType,
    extension: &'static str,
    media_type: &'static str,
    dimensions: (u32, u32),
    normalized_bytes: Option<Vec<u8>>,
}

type TrackedAssetInspection = (ObjectType, (u32, u32), String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedAsset {
    pub uuid: String,
    pub relative_path: String,
    pub media_type: String,
    pub intrinsic_dimensions: (u32, u32),
    pub original_filename: String,
    pub object_type: ObjectType,
}

/// Import and validate an asset without creating a note. Used by inline Markdown insertion.
pub fn import_tracked_asset(book: &Book, source_path: &str) -> CoreResult<ImportedAsset> {
    let source = Path::new(source_path);
    let inspected = inspect_image(source)?;
    let original_filename = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| CoreError::parse("image", "source filename is not valid UTF-8"))?
        .to_string();

    let assets_directory = book.root.join(ASSETS_DIRECTORY);
    std::fs::create_dir_all(&assets_directory)?;
    let file_stem = ulid::Ulid::new().to_string().to_lowercase();
    let file_name = format!("{file_stem}.{}", inspected.extension);
    let relative_path = format!("{ASSETS_DIRECTORY}/{file_name}");
    let final_path = assets_directory.join(&file_name);
    let temporary_path = assets_directory.join(format!(".{file_name}.importing"));

    if let Some(bytes) = &inspected.normalized_bytes {
        std::fs::write(&temporary_path, bytes)?;
    } else {
        std::fs::copy(source, &temporary_path)?;
    }
    if let Err(error) = std::fs::rename(&temporary_path, &final_path) {
        let _ = std::fs::remove_file(&temporary_path);
        return Err(error.into());
    }

    let uuid = match assign_asset_uuid(&book.root, &relative_path) {
        Ok(uuid) => uuid,
        Err(error) => {
            let _ = std::fs::remove_file(&final_path);
            return Err(error);
        }
    };

    Ok(ImportedAsset {
        uuid,
        relative_path,
        media_type: inspected.media_type.to_string(),
        intrinsic_dimensions: inspected.dimensions,
        original_filename,
        object_type: inspected.object_type,
    })
}

/// Import a first-class Picture or Drawing note. Failed note persistence rolls back the copied
/// asset and UUID sidecar so the book never retains a half-created object.
pub fn import_image_object(
    book: &Book,
    source_path: &str,
    requested_title: Option<&str>,
) -> CoreResult<NoteDto> {
    let imported = import_tracked_asset(book, source_path)?;
    let title = requested_title
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            Path::new(&imported.original_filename)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("Image")
                .to_string()
        });

    let mut note = Note::new(
        imported.object_type,
        title,
        book.config.markdown.dialect_version.clone(),
    );
    note.asset = Some(AssetMetadata {
        uuid: imported.uuid.clone(),
        media_type: imported.media_type.clone(),
        intrinsic_dimensions: imported.intrinsic_dimensions,
        original_filename: imported.original_filename.clone(),
    });

    if let Err(error) = book.save_note(&note) {
        rollback_import(book, &imported.relative_path);
        return Err(error);
    }
    Ok(NoteDto::from_note(&note))
}

/// Create a new blank Drawing note with a minimal starter SVG containing an empty embedded scene.
/// The note's body is empty; callers may populate it later (e.g., with linked-note references).
pub fn create_drawing_object(book: &Book, title: &str) -> CoreResult<NoteDto> {
    let blank_svg = blank_drawing_svg();
    let imported = write_asset_bytes(
        book,
        blank_svg.as_bytes(),
        "svg",
        "image/svg+xml",
        (800, 600),
        "drawing.svg",
    )?;
    let note_title = {
        let t = title.trim();
        if t.is_empty() {
            "Drawing".to_string()
        } else {
            t.to_string()
        }
    };
    let mut note = Note::new(
        ObjectType::Drawing,
        note_title,
        book.config.markdown.dialect_version.clone(),
    );
    note.asset = Some(AssetMetadata {
        uuid: imported.uuid.clone(),
        media_type: imported.media_type.clone(),
        intrinsic_dimensions: imported.intrinsic_dimensions,
        original_filename: imported.original_filename.clone(),
    });
    if let Err(error) = book.save_note(&note) {
        rollback_import(book, &imported.relative_path);
        return Err(error);
    }
    Ok(NoteDto::from_note(&note))
}

/// Overwrite the SVG asset for an existing Drawing note. The SVG is validated by `inspect_svg`
/// before writing. The asset UUID/filename are preserved; only the file contents change.
/// Returns the updated note DTO (dimensions may change if the new SVG differs).
pub fn save_drawing_svg(book: &Book, note_id: &str, svg: &str) -> CoreResult<NoteDto> {
    let id = crate::id::NoteId::parse(note_id)?;
    let mut note = book.store.read_note(&id)?;
    if note.object_type != ObjectType::Drawing {
        return Err(CoreError::InvalidBook(format!(
            "note '{note_id}' is not a Drawing"
        )));
    }
    let Some(asset) = &note.asset else {
        return Err(CoreError::InvalidBook(format!(
            "Drawing '{note_id}' has no asset"
        )));
    };
    let registry = AssetRegistry::scan(&book.root)?;
    let relative_path = registry.resolve(&asset.uuid).ok_or_else(|| {
        CoreError::InvalidBook(format!("asset UUID '{}' not found in registry", asset.uuid))
    })?;
    let asset_path = book.root.join(relative_path);

    // Validate the SVG (also normalises the prolog). inspect_svg returns InspectedImage.
    let inspected = inspect_svg(svg.as_bytes())?;
    let final_bytes = inspected
        .normalized_bytes
        .unwrap_or_else(|| svg.as_bytes().to_vec());

    write_atomic(&asset_path, &final_bytes)?;

    // Refresh dimensions in case the canvas was resized.
    let current_asset = note.asset.as_mut().unwrap();
    current_asset.intrinsic_dimensions = inspected.dimensions;
    note.metadata.dates.updated = chrono::Utc::now();
    book.save_note(&note)?;
    Ok(NoteDto::from_note(&note))
}

/// Return the raw SVG text for the Drawing note's asset file. Used by the frontend to seed the
/// Excalidraw editor. Returns an error if the note is not a Drawing or has no asset.
pub fn read_drawing_svg(book: &Book, note_id: &str) -> CoreResult<String> {
    let id = crate::id::NoteId::parse(note_id)?;
    let note = book.store.read_note(&id)?;
    if note.object_type != ObjectType::Drawing {
        return Err(CoreError::InvalidBook(format!(
            "note '{note_id}' is not a Drawing"
        )));
    }
    let Some(asset) = &note.asset else {
        return Err(CoreError::InvalidBook(format!(
            "Drawing '{note_id}' has no asset"
        )));
    };
    let registry = AssetRegistry::scan(&book.root)?;
    let relative_path = registry.resolve(&asset.uuid).ok_or_else(|| {
        CoreError::InvalidBook(format!("asset UUID '{}' not found in registry", asset.uuid))
    })?;
    let text = std::fs::read_to_string(book.root.join(relative_path))?;
    Ok(text)
}

/// Write raw bytes as a new tracked asset (temp → uuid → rename). Returns ImportedAsset on
/// success. On failure the temp file (if written) is cleaned up before returning the error.
fn write_asset_bytes(
    book: &Book,
    bytes: &[u8],
    extension: &str,
    media_type: &str,
    dimensions: (u32, u32),
    original_filename: &str,
) -> CoreResult<ImportedAsset> {
    let assets_directory = book.root.join(ASSETS_DIRECTORY);
    std::fs::create_dir_all(&assets_directory)?;
    let file_stem = ulid::Ulid::new().to_string().to_lowercase();
    let file_name = format!("{file_stem}.{extension}");
    let relative_path = format!("{ASSETS_DIRECTORY}/{file_name}");
    let final_path = assets_directory.join(&file_name);
    let temporary_path = assets_directory.join(format!(".{file_name}.importing"));

    std::fs::write(&temporary_path, bytes)?;
    if let Err(error) = std::fs::rename(&temporary_path, &final_path) {
        let _ = std::fs::remove_file(&temporary_path);
        return Err(error.into());
    }

    let uuid = match assign_asset_uuid(&book.root, &relative_path) {
        Ok(uuid) => uuid,
        Err(error) => {
            let _ = std::fs::remove_file(&final_path);
            return Err(error);
        }
    };

    Ok(ImportedAsset {
        uuid,
        relative_path,
        media_type: media_type.to_string(),
        intrinsic_dimensions: dimensions,
        original_filename: original_filename.to_string(),
        object_type: ObjectType::Drawing,
    })
}

/// A minimal valid SVG with an empty Excalidraw scene embedded in `<metadata>`.
/// The scene JSON is embedded as plain text, matching exactly what the frontend save
/// path writes (`metaEl.textContent = serializeAsJSON(...)`), so a freshly created
/// drawing reads back identically to a re-saved one.
fn blank_drawing_svg() -> String {
    let scene = r#"{"type":"excalidraw","version":2,"source":"syllepsis","elements":[],"appState":{"gridSize":null,"viewBackgroundColor":"transparent"},"files":{}}"#;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 600" width="800" height="600"><metadata>{scene}</metadata></svg>"#
    )
}

/// Resolve a tracked image UUID to bytes and media type for a self-contained frontend data URL.
pub fn asset_file(book: &Book, asset_uuid: &str) -> CoreResult<Option<(PathBuf, String)>> {
    let registry = AssetRegistry::scan(&book.root)?;
    let Some(relative_path) = registry.resolve(asset_uuid) else {
        return Ok(None);
    };
    let path = book.root.join(relative_path);
    let inspected = inspect_image(&path)?;
    Ok(Some((path, inspected.media_type.to_string())))
}

/// Re-inspect a tracked asset from disk rather than trusting editable note metadata.
pub fn inspect_tracked_asset(
    book: &Book,
    asset_uuid: &str,
) -> CoreResult<Option<TrackedAssetInspection>> {
    let registry = AssetRegistry::scan(&book.root)?;
    let Some(relative_path) = registry.resolve(asset_uuid) else {
        return Ok(None);
    };
    let inspected = inspect_image(&book.root.join(relative_path))?;
    Ok(Some((
        inspected.object_type,
        inspected.dimensions,
        inspected.media_type.to_string(),
    )))
}

/// Delete any `.{name}.importing` temp files left behind by a crashed import.
pub fn cleanup_stale_imports(book: &Book) -> CoreResult<()> {
    let assets_dir = book.root.join(ASSETS_DIRECTORY);
    if !assets_dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(&assets_dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if name.starts_with('.') && name.ends_with(".importing") {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    Ok(())
}

/// Inline asset paths a note references, or `None` when they cannot be known: a PIN-locked body
/// is ciphertext, so only the plaintext refs recorded at encryption time count.
pub(crate) fn inline_asset_references_of(note: &Note) -> Option<Vec<String>> {
    if note.is_pin_locked() {
        note.metadata.locked_asset_refs.clone()
    } else {
        Some(asset_references_in_body(&note.body))
    }
}

/// Book-relative `assets/...` paths of the inline images in a plaintext `body`. The PIN-lock
/// encrypt paths should store this in `metadata.locked_asset_refs` so the orphan sweep can still
/// see a locked note's images.
pub fn asset_references_in_body(body: &str) -> Vec<String> {
    extract_inline_asset_paths(body)
}

/// Inline `](assets/...)` link targets in `body`. A target that could escape `assets/` (`..`,
/// empty or absolute segments) is dropped: callers join the result onto the book root.
fn extract_inline_asset_paths(body: &str) -> Vec<String> {
    let mut paths = Vec::new();
    const PREFIX: &str = "](assets/";
    let mut remaining = body;
    while let Some(pos) = remaining.find(PREFIX) {
        remaining = &remaining[pos + 2..]; // skip past "](" → "assets/..."
        let Some(end) = remaining.find(')') else {
            break;
        };
        // A Markdown link title (`![a](assets/x.png "title")`) follows the target after whitespace.
        let target = remaining[..end]
            .split_whitespace()
            .next()
            .unwrap_or_default();
        if crate::sync::contained_join(Path::new(""), target).is_some() {
            paths.push(target.to_string());
        }
        remaining = &remaining[end + 1..];
    }
    paths
}

fn rollback_import(book: &Book, relative_path: &str) {
    let asset_path = book.root.join(relative_path);
    let sidecar_path = asset_path.with_file_name(format!(
        "{}.uuid",
        asset_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("asset")
    ));
    let _ = std::fs::remove_file(asset_path);
    let _ = std::fs::remove_file(sidecar_path);
}

/// Media type of a supported image, sniffed from its bytes rather than its file extension.
pub(crate) fn image_media_type_of_bytes(bytes: &[u8]) -> CoreResult<&'static str> {
    Ok(inspect_image_bytes(bytes)?.media_type)
}

fn inspect_image(path: &Path) -> CoreResult<InspectedImage> {
    inspect_image_bytes(&std::fs::read(path)?)
}

fn inspect_image_bytes(bytes: &[u8]) -> CoreResult<InspectedImage> {
    if crate::embeddings::image_input::is_svg_bytes(bytes) {
        return inspect_svg(bytes);
    }

    let format = image::guess_format(bytes)
        .map_err(|_| CoreError::parse("image", "unsupported or corrupt image data"))?;
    let (extension, media_type) = match format {
        image::ImageFormat::Png => ("png", "image/png"),
        image::ImageFormat::Jpeg => ("jpg", "image/jpeg"),
        image::ImageFormat::Gif => ("gif", "image/gif"),
        image::ImageFormat::WebP => ("webp", "image/webp"),
        _ => {
            return Err(CoreError::parse(
                "image",
                "only PNG, JPEG, GIF, WebP, and SVG are supported",
            ))
        }
    };
    debug_assert!(SUPPORTED_RASTER_EXTENSIONS.contains(&extension));
    let reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| CoreError::parse("image", "could not detect image format"))?;
    let dimensions = reader
        .into_dimensions()
        .map_err(|_| CoreError::parse("image", "could not read image dimensions"))?;
    validate_dimensions(dimensions)?;
    Ok(InspectedImage {
        object_type: ObjectType::Picture,
        extension,
        media_type,
        dimensions,
        normalized_bytes: None,
    })
}

fn validate_dimensions((width, height): (u32, u32)) -> CoreResult<()> {
    if width == 0 || height == 0 {
        return Err(CoreError::parse(
            "image",
            "image dimensions must be positive",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "image_assets_tests/mod.rs"]
mod tests;
