//! Make the canonical embedder available without requiring user setup.

use std::{
    fs::{File, OpenOptions},
    io::{self, BufReader},
    path::{Path, PathBuf},
};

use syllepsis_core::onnx::manifest::LEGACY_EMBEDDINGGEMMA_300M_ID;
use syllepsis_core::onnx::verify::verify_file;
use syllepsis_core::onnx::{
    builtin, check_model_fits_device_memory, download_missing, total_physical_memory_mb,
    FileIntegrity, HttpModelFetcher, ModelCache, ModelManifest, BUNDLED_LLM_ID, EMBEDDINGGEMMA_ID,
};
use syllepsis_core::storage::layout;
use tauri::{AppHandle, Manager};

use crate::model_provisioning_runner::resume_embedding_queue;
use crate::state::models_root_from_app_data;

pub fn provision_default_embedding_model(app: &AppHandle) -> Result<(), String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("resolve app data dir: {error}"))?;
    let destination_root = models_root_from_app_data(&app_data_dir);
    remove_every_retired_model_cache(&destination_root);
    let manifest = embedding_manifest()?;
    if !model_fits_this_device(&manifest) {
        return Ok(());
    }
    let destination_cache = ModelCache::new(&destination_root);
    if destination_cache.is_cached(&manifest) {
        return Ok(());
    }

    let archive_path = app
        .path()
        .resource_dir()
        .ok()
        .map(|resource_dir| bundled_model_archive_path(&resource_dir));
    if install_from_bundled_archive(archive_path.as_deref(), &destination_cache, &manifest)
        == BundledInstallOutcome::Installed
    {
        resume_embedding_queue(app);
        return Ok(());
    }

    spawn_download_fallback(app.clone(), destination_root);
    Ok(())
}

/// Model caches no build loads any more (EmbeddingGemma 300M was replaced by EmbeddingGemma 2;
/// its id is migrated on read). Deleting them frees the disk the old weights held.
const RETIRED_MODEL_IDS: &[&str] = &[LEGACY_EMBEDDINGGEMMA_300M_ID];

/// Delete every [`RETIRED_MODEL_IDS`] cache under `models_root`. Run at startup on every
/// platform: desktop from the bundle install, phones from the provisioning thread.
pub(crate) fn remove_every_retired_model_cache(models_root: &Path) {
    remove_retired_model_caches(models_root, RETIRED_MODEL_IDS);
}

/// Delete `{models_root}/{id}` for each retired id. Touches nothing but a real directory directly
/// under the models root named exactly like a retired id: never a symlink (its target could be
/// anywhere), never a path an id could climb out with, never a folder holding a book config (the
/// models root is overridable, so it could be pointed at a folder of books). Failures are
/// logged: a leftover cache costs disk space, not correctness.
fn remove_retired_model_caches(models_root: &Path, retired_ids: &[&str]) {
    for id in retired_ids {
        let is_plain_directory_name =
            !id.is_empty() && *id != "." && *id != ".." && !id.contains(['/', '\\']);
        if !is_plain_directory_name {
            tracing::warn!(
                id,
                "refusing to remove a retired model cache with an unsafe id"
            );
            continue;
        }
        let directory = models_root.join(id);
        match std::fs::symlink_metadata(&directory) {
            Ok(metadata) if metadata.is_dir() && directory.join(layout::CONFIG_FILE).exists() => {
                tracing::warn!(id, "retired model cache path holds a book; left alone");
            }
            Ok(metadata) if metadata.is_dir() => match std::fs::remove_dir_all(&directory) {
                Ok(()) => tracing::info!(id, "removed retired model cache"),
                Err(error) => {
                    tracing::warn!(id, error = %error, "could not remove retired model cache")
                }
            },
            Ok(_) => tracing::warn!(
                id,
                "retired model cache path is not a directory; left alone"
            ),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(id, error = %error, "could not inspect retired model cache")
            }
        }
    }
}

/// Install the bundled local LLM on first launch. A changed manifest file name intentionally
/// makes an older model cache incomplete, so this also migrates desktop-model installations to
/// the QAT-mobile export without altering the stable configured model id.
pub fn provision_bundled_local_llm(app: &AppHandle) -> Result<(), String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("resolve app data dir: {error}"))?;
    let destination_root = models_root_from_app_data(&app_data_dir);
    let manifest = local_llm_manifest()?;
    if !model_fits_this_device(&manifest) {
        return Ok(());
    }
    let destination_cache = ModelCache::new(&destination_root);
    if destination_cache.is_cached(&manifest) {
        return Ok(());
    }

    let archive_path = app
        .path()
        .resource_dir()
        .ok()
        .map(|resource_dir| bundled_model_archive_path(&resource_dir));
    // A failed extraction must not stop the app from launching (it would fail again on every
    // launch): log it and download instead; until then the model shows as not installed.
    if install_from_bundled_archive(archive_path.as_deref(), &destination_cache, &manifest)
        == BundledInstallOutcome::Installed
    {
        return Ok(());
    }

    spawn_llm_download_fallback(destination_root);
    Ok(())
}

/// The RAM gate for automatic provisioning: never unpack or download a model this device cannot
/// load. Not an error: the model shows as unavailable on this device in Settings.
fn model_fits_this_device(manifest: &ModelManifest) -> bool {
    match check_model_fits_device_memory(manifest, total_physical_memory_mb()) {
        Ok(()) => true,
        Err(error) => {
            tracing::info!(error = %error, "skipping model provisioning");
            false
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum BundledInstallOutcome {
    Installed,
    NeedsDownload,
}

/// Install a model from the app's resource archive. Any failure is logged and reported as
/// `NeedsDownload`, never returned, so callers fall back to the download path.
fn install_from_bundled_archive(
    archive_path: Option<&Path>,
    destination_cache: &ModelCache,
    manifest: &ModelManifest,
) -> BundledInstallOutcome {
    let Some(archive_path) = archive_path.filter(|path| path.is_file()) else {
        return BundledInstallOutcome::NeedsDownload;
    };
    match extract_bundled_model_archive(archive_path, destination_cache, manifest) {
        Ok(()) => BundledInstallOutcome::Installed,
        Err(error) => {
            tracing::error!(
                error = %error,
                model = %manifest.id,
                "bundled model installation failed; downloading replacement"
            );
            BundledInstallOutcome::NeedsDownload
        }
    }
}

fn embedding_manifest() -> Result<ModelManifest, String> {
    builtin(EMBEDDINGGEMMA_ID).ok_or_else(|| "EmbeddingGemma manifest is unavailable".to_string())
}

fn local_llm_manifest() -> Result<ModelManifest, String> {
    builtin(BUNDLED_LLM_ID).ok_or_else(|| "bundled local LLM manifest is unavailable".to_string())
}

fn bundled_model_archive_path(resource_dir: &Path) -> PathBuf {
    resource_dir.join("model-archives").join("models.tar.xz")
}

/// Extract only one model from the app resource archive. Files are staged beside their final
/// paths and renamed only after every expected byte count has been written, so an interrupted
/// first launch cannot leave a cache that looks complete.
fn extract_bundled_model_archive(
    archive_path: &Path,
    destination: &ModelCache,
    manifest: &ModelManifest,
) -> Result<(), String> {
    let mut temporary_paths = Vec::with_capacity(manifest.files.len());
    let result = (|| {
        std::fs::create_dir_all(destination.model_dir(manifest))
            .map_err(|error| error.to_string())?;
        let archive_file = File::open(archive_path).map_err(|error| error.to_string())?;
        let decoder = xz2::read::XzDecoder::new(BufReader::new(archive_file));
        let mut archive = tar::Archive::new(decoder);

        for entry in archive.entries().map_err(|error| error.to_string())? {
            let mut entry = entry.map_err(|error| error.to_string())?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let archive_entry_path = entry.path().map_err(|error| error.to_string())?;
            let Some(model_file) = manifest
                .files
                .iter()
                .find(|file| archive_entry_matches_model_file(&archive_entry_path, manifest, file))
            else {
                continue;
            };

            let destination_path = destination.file_path(manifest, model_file);
            let temporary_path = temporary_copy_path(&destination_path);
            let _ = std::fs::remove_file(&temporary_path);
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary_path)
                .map_err(|error| error.to_string())?;
            let written = io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
            if model_file
                .size_bytes
                .is_some_and(|expected| expected != written)
            {
                return Err(format!(
                    "bundled archive entry {} has an unexpected size",
                    model_file.file_name()
                ));
            }
            temporary_paths.push((temporary_path.clone(), destination_path));
            // Hash before the rename so a tampered or corrupted archive entry can never become a
            // cache that looks complete. The temp file is also removed by the cleanup below.
            verify_extracted_file(&temporary_path, model_file)?;
        }

        if temporary_paths.len() != manifest.files.len() {
            return Err(format!(
                "bundled archive does not contain every file for {}",
                manifest.id
            ));
        }
        for (temporary_path, destination_path) in &temporary_paths {
            std::fs::rename(temporary_path, destination_path).map_err(|error| error.to_string())?;
        }
        destination
            .is_cached(manifest)
            .then_some(())
            .ok_or_else(|| "bundled archive extraction did not produce a complete cache".into())
    })();
    if result.is_err() {
        for (temporary_path, _) in temporary_paths {
            let _ = std::fs::remove_file(temporary_path);
        }
    }
    result
}

/// Check an extracted file against its manifest sha256. On a mismatch the file is deleted and an
/// error returned; a manifest entry with no pinned hash is accepted (nothing to compare).
fn verify_extracted_file(
    extracted_path: &Path,
    model_file: &syllepsis_core::onnx::ModelFile,
) -> Result<(), String> {
    let integrity = verify_file(extracted_path, model_file.sha256.as_deref())
        .map_err(|error| format!("hash {}: {error}", model_file.file_name()))?;
    match integrity {
        FileIntegrity::Verified | FileIntegrity::Unverified => Ok(()),
        FileIntegrity::Mismatch { expected, actual } => {
            let _ = std::fs::remove_file(extracted_path);
            Err(format!(
                "bundled archive entry {} failed sha256 verification (expected {expected}, got {actual})",
                model_file.file_name()
            ))
        }
    }
}

fn archive_entry_matches_model_file(
    archive_path: &Path,
    manifest: &ModelManifest,
    file: &syllepsis_core::onnx::ModelFile,
) -> bool {
    let components: Vec<_> = archive_path
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .filter(|component| *component != ".")
        .collect();
    components == [manifest.id.as_str(), file.file_name()]
}

fn temporary_copy_path(destination: &Path) -> PathBuf {
    destination.with_extension(format!(
        "{}.installing",
        destination
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("model")
    ))
}

fn spawn_download_fallback(app: AppHandle, destination_root: PathBuf) {
    std::thread::Builder::new()
        .name("syllepsis-model-bootstrap".into())
        .spawn(move || {
            let result = (|| {
                let manifest = embedding_manifest()?;
                let fetcher = HttpModelFetcher::new().map_err(|error| error.to_string())?;
                download_missing(&ModelCache::new(destination_root), &manifest, &fetcher)
                    .map_err(|error| error.to_string())?;
                Ok::<(), String>(())
            })();
            match result {
                Ok(()) => resume_embedding_queue(&app),
                Err(error) => tracing::error!(
                    error = %error,
                    "automatic EmbeddingGemma provisioning failed"
                ),
            }
        })
        .expect("start embedding model bootstrap");
}

fn spawn_llm_download_fallback(destination_root: PathBuf) {
    std::thread::Builder::new()
        .name("syllepsis-llm-model-bootstrap".into())
        .spawn(move || {
            let result = (|| {
                let manifest = local_llm_manifest()?;
                let fetcher = HttpModelFetcher::new().map_err(|error| error.to_string())?;
                download_missing(&ModelCache::new(destination_root), &manifest, &fetcher)
                    .map_err(|error| error.to_string())?;
                Ok::<(), String>(())
            })();
            if let Err(error) = result {
                tracing::error!(error = %error, "automatic local LLM provisioning failed");
            }
        })
        .expect("start local LLM model bootstrap");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use syllepsis_core::onnx::manifest::FileRole;
    use syllepsis_core::onnx::ModelFile;

    #[test]
    fn bundled_archive_installs_a_complete_small_manifest() {
        let archive_directory = tempfile::tempdir().unwrap();
        let destination_directory = tempfile::tempdir().unwrap();
        let mut manifest = embedding_manifest().unwrap();
        manifest.files = vec![ModelFile {
            repo_path: "model.bin".into(),
            role: FileRole::Weights,
            sha256: None,
            size_bytes: Some(4),
        }];
        let destination = ModelCache::new(destination_directory.path());
        let archive_path = archive_directory.path().join("models.tar.xz");
        let archive_file = File::create(&archive_path).unwrap();
        let encoder = xz2::write::XzEncoder::new(archive_file, 6);
        let mut archive = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(4);
        header.set_mode(0o600);
        header.set_cksum();
        archive
            .append_data(
                &mut header,
                format!("./{}/model.bin", manifest.id),
                &b"data"[..],
            )
            .unwrap();
        let mut encoder = archive.into_inner().unwrap();
        encoder.flush().unwrap();
        encoder.finish().unwrap();

        extract_bundled_model_archive(&archive_path, &destination, &manifest).unwrap();

        assert!(destination.is_cached(&manifest));
    }

    /// sha256 of the bytes `data`.
    const SHA256_OF_DATA: &str = "3a6eb0790f39ac87c94f3856b2dd2c5d110e6811602261a9a923d3bb23adc8b7";

    /// Write a one-file `models.tar.xz` holding `data` and return a manifest pinning `sha256`.
    fn single_file_archive_and_manifest(archive_path: &Path, sha256: &str) -> ModelManifest {
        let mut manifest = embedding_manifest().unwrap();
        manifest.files = vec![ModelFile {
            repo_path: "model.bin".into(),
            role: FileRole::Weights,
            sha256: Some(sha256.to_string()),
            size_bytes: Some(4),
        }];
        let encoder = xz2::write::XzEncoder::new(File::create(archive_path).unwrap(), 6);
        let mut archive = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(4);
        header.set_mode(0o600);
        header.set_cksum();
        archive
            .append_data(
                &mut header,
                format!("./{}/model.bin", manifest.id),
                &b"data"[..],
            )
            .unwrap();
        let mut encoder = archive.into_inner().unwrap();
        encoder.flush().unwrap();
        encoder.finish().unwrap();
        manifest
    }

    #[test]
    fn bundled_archive_with_a_matching_sha256_installs() {
        let archive_directory = tempfile::tempdir().unwrap();
        let destination_directory = tempfile::tempdir().unwrap();
        let archive_path = archive_directory.path().join("models.tar.xz");
        let manifest = single_file_archive_and_manifest(&archive_path, SHA256_OF_DATA);
        let destination = ModelCache::new(destination_directory.path());

        extract_bundled_model_archive(&archive_path, &destination, &manifest).unwrap();

        assert!(destination.is_cached(&manifest));
    }

    #[test]
    fn bundled_archive_with_a_mismatched_sha256_is_rejected_and_leaves_no_files() {
        let archive_directory = tempfile::tempdir().unwrap();
        let destination_directory = tempfile::tempdir().unwrap();
        let archive_path = archive_directory.path().join("models.tar.xz");
        let manifest = single_file_archive_and_manifest(&archive_path, &"0".repeat(64));
        let destination = ModelCache::new(destination_directory.path());

        let error = extract_bundled_model_archive(&archive_path, &destination, &manifest)
            .expect_err("a hash mismatch must fail the extraction");

        assert!(error.contains("sha256"), "{error}");
        assert!(!destination.is_cached(&manifest));
        let model_directory = destination.model_dir(&manifest);
        let leftovers: Vec<_> = std::fs::read_dir(&model_directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(
            leftovers.is_empty(),
            "extracted file left behind: {leftovers:?}"
        );
    }

    #[test]
    fn corrupt_bundled_archive_falls_back_to_download_without_an_error() {
        let archive_directory = tempfile::tempdir().unwrap();
        let destination_directory = tempfile::tempdir().unwrap();
        let manifest = local_llm_manifest().unwrap();
        let destination = ModelCache::new(destination_directory.path());
        let archive_path = archive_directory.path().join("models.tar.xz");
        std::fs::write(&archive_path, b"not an xz archive").unwrap();

        let outcome = install_from_bundled_archive(Some(&archive_path), &destination, &manifest);

        assert_eq!(outcome, BundledInstallOutcome::NeedsDownload);
        assert!(!destination.is_cached(&manifest));
    }

    #[test]
    fn only_retired_model_directories_are_removed() {
        let models = tempfile::tempdir().unwrap();
        let retired = models.path().join(LEGACY_EMBEDDINGGEMMA_300M_ID);
        std::fs::create_dir_all(retired.join("onnx")).unwrap();
        std::fs::write(retired.join("onnx/model.onnx"), b"old weights").unwrap();
        let current = models.path().join(EMBEDDINGGEMMA_ID);
        std::fs::create_dir_all(&current).unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("keep.txt"), b"keep").unwrap();

        remove_retired_model_caches(models.path(), &[LEGACY_EMBEDDINGGEMMA_300M_ID, "..", ""]);
        assert!(!retired.exists());
        assert!(current.exists(), "the current model is kept");
        assert!(
            models.path().exists(),
            "'..' and '' never resolve to the root or above"
        );

        // A symlink named like a retired id is not followed.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), &retired).unwrap();
            remove_retired_model_caches(models.path(), &[LEGACY_EMBEDDINGGEMMA_300M_ID]);
            assert!(outside.path().join("keep.txt").exists());
        }
        // A book that happens to carry a retired id as its folder name is never touched.
        let book = models.path().join(LEGACY_EMBEDDINGGEMMA_300M_ID);
        let _ = std::fs::remove_file(&book);
        std::fs::create_dir_all(&book).unwrap();
        std::fs::write(book.join(layout::CONFIG_FILE), b"title: notes\n").unwrap();
        remove_retired_model_caches(models.path(), &[LEGACY_EMBEDDINGGEMMA_300M_ID]);
        assert!(book.join(layout::CONFIG_FILE).exists());
        // Nothing there at all is fine.
        remove_retired_model_caches(&models.path().join("absent"), RETIRED_MODEL_IDS);
    }

    #[test]
    fn missing_bundled_archive_needs_download() {
        let destination_directory = tempfile::tempdir().unwrap();
        let manifest = local_llm_manifest().unwrap();
        let destination = ModelCache::new(destination_directory.path());
        let missing_archive = destination_directory.path().join("absent.tar.xz");

        for archive_path in [None, Some(missing_archive.as_path())] {
            assert_eq!(
                install_from_bundled_archive(archive_path, &destination, &manifest),
                BundledInstallOutcome::NeedsDownload
            );
        }
    }
}
