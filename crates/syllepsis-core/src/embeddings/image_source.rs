//! Which image a Picture or Drawing note's image vector describes, and the hash its freshness is
//! judged by.
//!
//! The source hash covers the image's *content* (not its path or mtime), so another device that
//! syncs the same bytes finds the stored vector fresh, plus every setting that shapes the encoder
//! input. Hashing an image costs a full read, so [`AssetContentHashCache`] (one per open book)
//! keeps each asset's hash until the file's change marker moves.
//!
//! A note whose asset is not on disk yet (still syncing, or the registry cannot be read) is
//! [`NoteImageExpectation::Unavailable`]: nothing is queued for it and a stored vector of the same
//! asset is kept, because the bytes that would judge it are not here to look at.

use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::config::ImageEmbeddingConfig;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::{Note, ObjectType};
use crate::storage::{Book, NoteStore};
use crate::sync::AssetRegistry;

/// Bump when image preprocessing changes what the encoder sees for the same bytes and settings
/// (resampler, SVG renderer or its sandbox, alpha compositing) or which formats decode (the
/// `image` crate features in Cargo.toml): every image vector and stored "undecodable" verdict is
/// then judged again.
pub const IMAGE_PREPROCESS_POLICY_VERSION: &str =
    "gemma4-pillow-bicubic-v1+resvg-target-size-v1+decoders-png-jpeg-gif-webp";

/// Read buffer for streaming an asset through SHA-256.
const HASH_READ_BUFFER_BYTES: usize = 64 * 1024;

/// What says a file may have changed. Length and mtime alone miss a same-length rewrite that
/// restores the old mtime (`rsync -t`, `cp -p`, sync clients); on unix the inode change time,
/// which no tool can set back, and the inode (atomic replace) close that gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileChangeMarker {
    length: u64,
    modified: SystemTime,
    #[cfg(unix)]
    inode_change: (i64, i64),
    #[cfg(unix)]
    inode: u64,
}

impl FileChangeMarker {
    fn of(metadata: &std::fs::Metadata) -> std::io::Result<FileChangeMarker> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(FileChangeMarker {
            length: metadata.len(),
            modified: metadata.modified()?,
            #[cfg(unix)]
            inode_change: (metadata.ctime(), metadata.ctime_nsec()),
            #[cfg(unix)]
            inode: metadata.ino(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CachedAssetHash {
    marker: FileChangeMarker,
    content_sha256: [u8; 32],
}

/// Content hashes of a book's assets, reused while a file's [`FileChangeMarker`] is unchanged.
#[derive(Debug, Default)]
pub struct AssetContentHashCache {
    entries: Mutex<HashMap<PathBuf, CachedAssetHash>>,
}

impl AssetContentHashCache {
    pub fn content_sha256(&self, path: &Path) -> std::io::Result<[u8; 32]> {
        let marker = FileChangeMarker::of(&std::fs::metadata(path)?)?;
        let cached = self
            .entries
            .lock()
            .ok()
            .and_then(|entries| entries.get(path).copied());
        if let Some(hit) = cached.filter(|hit| hit.marker == marker) {
            return Ok(hit.content_sha256);
        }
        let content_sha256 = stream_sha256(path)?;
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(
                path.to_path_buf(),
                CachedAssetHash {
                    marker,
                    content_sha256,
                },
            );
        }
        Ok(content_sha256)
    }
}

fn stream_sha256(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; HASH_READ_BUFFER_BYTES];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(hasher.finalize().into());
        }
        hasher.update(&buffer[..read]);
    }
}

/// The source hash of an image vector: content plus every setting that shapes the encoder input
/// or the unembeddable verdict.
pub fn image_source_hash(content_sha256: &[u8; 32], config: &ImageEmbeddingConfig) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(content_sha256);
    hasher.update((config.soft_token_budget as u64).to_le_bytes());
    hasher.update(u64::from(config.max_decoded_megapixels).to_le_bytes());
    hasher.update(IMAGE_PREPROCESS_POLICY_VERSION.as_bytes());
    hasher.finalize().into()
}

/// An image a note's vector should describe, present on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteImageSource {
    pub asset_uuid: String,
    pub path: PathBuf,
    pub source_hash: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteImageExpectation {
    /// Not a Picture/Drawing with an asset, or image embedding is off: no image vector belongs.
    NotApplicable,
    /// The note has an image, but its bytes are not readable here (yet).
    Unavailable {
        asset_uuid: String,
    },
    Available(NoteImageSource),
}

/// Whether a note type carries one image that the note *is*.
pub fn note_is_image_object(note: &Note) -> bool {
    matches!(note.object_type, ObjectType::Picture | ObjectType::Drawing) && note.asset.is_some()
}

/// Resolves notes to their images for one pass. The asset registry is scanned on the first image
/// note only, so a pass over a book without pictures never walks the book.
pub struct ImageSourceResolver {
    book_root: PathBuf,
    config: ImageEmbeddingConfig,
    /// The configured model has a vision encoder; with a text-only model no note expects an image.
    model_embeds_images: bool,
    hashes: Arc<AssetContentHashCache>,
    registry: OnceLock<Option<AssetRegistry>>,
}

impl ImageSourceResolver {
    pub fn new(
        book_root: &Path,
        config: &ImageEmbeddingConfig,
        model_embeds_images: bool,
        hashes: Arc<AssetContentHashCache>,
    ) -> ImageSourceResolver {
        ImageSourceResolver {
            book_root: book_root.to_path_buf(),
            config: config.clone(),
            model_embeds_images,
            hashes,
            registry: OnceLock::new(),
        }
    }

    pub fn config(&self) -> &ImageEmbeddingConfig {
        &self.config
    }

    fn registry(&self) -> Option<&AssetRegistry> {
        self.registry
            .get_or_init(|| match AssetRegistry::scan(&self.book_root) {
                Ok(registry) => Some(registry),
                Err(error) => {
                    tracing::warn!(error = %error, "cannot scan assets; image vectors left as they are");
                    None
                }
            })
            .as_ref()
    }

    pub fn resolve(&self, note: &Note) -> NoteImageExpectation {
        let Some(asset) = note.asset.as_ref().filter(|_| note_is_image_object(note)) else {
            return NoteImageExpectation::NotApplicable;
        };
        if !self.config.enabled || !self.model_embeds_images {
            return NoteImageExpectation::NotApplicable;
        }
        let unavailable = || NoteImageExpectation::Unavailable {
            asset_uuid: asset.uuid.clone(),
        };
        let Some(relative_path) = self
            .registry()
            .and_then(|registry: &AssetRegistry| registry.resolve(&asset.uuid))
        else {
            return unavailable();
        };
        let path = self.book_root.join(relative_path);
        match self.hashes.content_sha256(&path) {
            Ok(content_sha256) => NoteImageExpectation::Available(NoteImageSource {
                asset_uuid: asset.uuid.clone(),
                source_hash: image_source_hash(&content_sha256, &self.config),
                path,
            }),
            Err(error) => {
                if error.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(note = %crate::log_redaction::loggable(&note.id), error = %crate::log_redaction::loggable(&error), "cannot read image asset");
                }
                unavailable()
            }
        }
    }
}

/// The Picture/Drawing notes whose image is one of `changed_asset_paths` (book-relative, as the
/// file watcher reports them), with one registry scan. A deleted asset maps to no note: its note
/// then reads [`NoteImageExpectation::Unavailable`] and keeps its vector, so nothing is lost.
pub fn image_note_ids_for_asset_paths(
    book: &Book,
    changed_asset_paths: &BTreeSet<String>,
) -> CoreResult<Vec<NoteId>> {
    if changed_asset_paths.is_empty() {
        return Ok(Vec::new());
    }
    let registry = AssetRegistry::scan(&book.root)?;
    let changed_uuids: BTreeSet<&str> = registry
        .entries()
        .filter(|(_, path)| changed_asset_paths.contains(*path))
        .map(|(uuid, _)| uuid)
        .collect();
    if changed_uuids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(note_is_image_object)
        .filter(|note| {
            note.asset
                .as_ref()
                .is_some_and(|asset| changed_uuids.contains(asset.uuid.as_str()))
        })
        .map(|note| note.id)
        .collect())
}

#[cfg(test)]
#[path = "image_source_tests.rs"]
mod tests;
