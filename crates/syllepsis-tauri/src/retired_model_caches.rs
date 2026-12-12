//! Deleting model caches no build loads any more, at startup on every platform.

use std::io;
use std::path::Path;

use syllepsis_core::onnx::manifest::LEGACY_EMBEDDINGGEMMA_300M_ID;
use syllepsis_core::storage::layout;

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

#[cfg(test)]
mod tests {
    use super::*;
    use syllepsis_core::onnx::EMBEDDINGGEMMA_ID;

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
}
