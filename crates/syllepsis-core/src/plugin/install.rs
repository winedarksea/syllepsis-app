//! Installing a user plugin into the layout discovery scans: `<user_dir>/<id>/{plugin.json,
//! <entry_wasm>}`.
//!
//! The plugin contract has no metadata exported from the `.wasm` itself (identity, kind, and
//! capabilities live only in `plugin.json`), so a bare `.wasm` cannot be installed: the host would
//! not know which hook it serves or what it may do. Install therefore requires the manifest. The
//! user may pick the plugin directory, its `plugin.json`, or the `.wasm` next to a `plugin.json`
//! (what the Settings file picker offers), and the manifest is validated before anything is copied.

use std::path::{Path, PathBuf};

use crate::error::{CoreError, CoreResult};

use super::manifest::{PluginManifest, MANIFEST_FILE_NAME};

/// Prefix for the temporary directory an install is staged in. Discovery skips dot-prefixed
/// entries, so a staging directory left by a crash is never loaded as a plugin.
const INSTALL_STAGING_PREFIX: &str = ".installing-";

/// Install the plugin at `source_path` into `user_plugin_dir`, replacing an existing user plugin
/// with the same id. Returns the validated manifest. The plugin loads on next launch.
pub fn install_user_plugin(
    user_plugin_dir: &Path,
    source_path: &Path,
) -> CoreResult<PluginManifest> {
    let manifest_path = resolve_manifest_path(source_path)?;
    let manifest_bytes = std::fs::read(&manifest_path).map_err(|e| {
        CoreError::Plugin(format!(
            "read plugin manifest {}: {e}",
            manifest_path.display()
        ))
    })?;
    let manifest = PluginManifest::from_json(&manifest_bytes)?;
    let source_dir = manifest_path.parent().unwrap_or(Path::new("."));
    let source_wasm = source_dir.join(&manifest.entry_wasm);
    if !source_wasm.is_file() {
        return Err(CoreError::Plugin(format!(
            "plugin '{}' entry_wasm not found at {}",
            manifest.id,
            source_wasm.display()
        )));
    }
    if source_path.is_file() && source_path != manifest_path {
        // The user picked a `.wasm`: it must be the module this manifest describes, otherwise we
        // would install a different binary than the one they chose.
        let picked_name = source_path.file_name().and_then(|n| n.to_str());
        if picked_name != Some(manifest.entry_wasm.as_str()) {
            return Err(CoreError::Plugin(format!(
                "{} does not match the entry_wasm '{}' declared by {}",
                source_path.display(),
                manifest.entry_wasm,
                manifest_path.display()
            )));
        }
    }

    std::fs::create_dir_all(user_plugin_dir)?;
    let staging_dir = user_plugin_dir.join(format!(
        "{INSTALL_STAGING_PREFIX}{}-{}",
        manifest.id,
        ulid::Ulid::new()
    ));
    let staged = stage_plugin_files(&staging_dir, &manifest_bytes, &source_wasm, &manifest);
    if let Err(error) = staged {
        let _ = std::fs::remove_dir_all(&staging_dir);
        return Err(error);
    }
    let installed_dir = user_plugin_dir.join(&manifest.id);
    if installed_dir.exists() {
        if let Err(error) = std::fs::remove_dir_all(&installed_dir) {
            let _ = std::fs::remove_dir_all(&staging_dir);
            return Err(CoreError::Plugin(format!(
                "replace existing plugin at {}: {error}",
                installed_dir.display()
            )));
        }
    }
    std::fs::rename(&staging_dir, &installed_dir).map_err(|e| {
        let _ = std::fs::remove_dir_all(&staging_dir);
        CoreError::Plugin(format!(
            "install plugin to {}: {e}",
            installed_dir.display()
        ))
    })?;
    Ok(manifest)
}

/// Map whatever the user picked to the `plugin.json` that describes it.
fn resolve_manifest_path(source_path: &Path) -> CoreResult<PathBuf> {
    if source_path.is_dir() {
        return existing_manifest(source_path.join(MANIFEST_FILE_NAME));
    }
    if !source_path.is_file() {
        return Err(CoreError::Plugin(format!(
            "plugin source {} does not exist",
            source_path.display()
        )));
    }
    if source_path.file_name().and_then(|n| n.to_str()) == Some(MANIFEST_FILE_NAME) {
        return Ok(source_path.to_path_buf());
    }
    let sibling = source_path
        .parent()
        .unwrap_or(Path::new("."))
        .join(MANIFEST_FILE_NAME);
    existing_manifest(sibling)
}

fn existing_manifest(manifest_path: PathBuf) -> CoreResult<PathBuf> {
    if manifest_path.is_file() {
        Ok(manifest_path)
    } else {
        Err(CoreError::Plugin(format!(
            "a plugin must ship a {MANIFEST_FILE_NAME} manifest next to its .wasm; none found at {}",
            manifest_path.display()
        )))
    }
}

fn stage_plugin_files(
    staging_dir: &Path,
    manifest_bytes: &[u8],
    source_wasm: &Path,
    manifest: &PluginManifest,
) -> CoreResult<()> {
    std::fs::create_dir_all(staging_dir)?;
    std::fs::copy(source_wasm, staging_dir.join(&manifest.entry_wasm))?;
    std::fs::write(staging_dir.join(MANIFEST_FILE_NAME), manifest_bytes)?;
    Ok(())
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
