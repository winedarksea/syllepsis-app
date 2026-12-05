//! Install-layout tests: whatever the user picks, the result must be something
//! [`PluginRegistry::discover`] actually loads.

use tempfile::tempdir;

use super::*;
use crate::plugin::manifest::PLUGIN_MANIFEST_FORMAT;
use crate::plugin::registry::{PluginRegistry, PluginSource};

const ENTRY_WASM_BYTES: &[u8] = b"\0asm\x01\0\0\0";

/// A built plugin directory as a plugin author ships it: `plugin.json` + `entry.wasm`.
fn write_source_plugin(root: &Path, id: &str) -> PathBuf {
    let dir = root.join(format!("{id}-build"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("entry.wasm"), ENTRY_WASM_BYTES).unwrap();
    std::fs::write(
        dir.join(MANIFEST_FILE_NAME),
        format!(
            r#"{{"format":"{PLUGIN_MANIFEST_FORMAT}","id":"{id}","name":"Example {id}","version":"1","kind":"import_source","entry_wasm":"entry.wasm"}}"#
        ),
    )
    .unwrap();
    dir
}

fn assert_discoverable_user_plugin(user_dir: &Path, id: &str) {
    let registry = PluginRegistry::discover(None, Some(user_dir));
    let installed = registry
        .get(id)
        .unwrap_or_else(|| panic!("installed plugin '{id}' must be discovered"));
    assert_eq!(installed.source, PluginSource::User);
    assert_eq!(
        std::fs::read(&installed.wasm_path).unwrap(),
        ENTRY_WASM_BYTES
    );
    assert_eq!(
        registry.all().len(),
        1,
        "no stray entries such as staging dirs"
    );
}

#[test]
fn installing_the_picked_wasm_copies_it_with_its_manifest_into_the_discovered_layout() {
    let dir = tempdir().unwrap();
    let source = write_source_plugin(dir.path(), "example");
    let user_dir = dir.path().join("user-plugins");
    let manifest = install_user_plugin(&user_dir, &source.join("entry.wasm")).unwrap();
    assert_eq!(manifest.id, "example");
    assert!(user_dir.join("example").join(MANIFEST_FILE_NAME).is_file());
    assert_discoverable_user_plugin(&user_dir, "example");
}

#[test]
fn installing_a_plugin_directory_or_its_manifest_works_too() {
    let dir = tempdir().unwrap();
    let source = write_source_plugin(dir.path(), "example");
    let from_dir = dir.path().join("from-dir");
    install_user_plugin(&from_dir, &source).unwrap();
    assert_discoverable_user_plugin(&from_dir, "example");
    let from_manifest = dir.path().join("from-manifest");
    install_user_plugin(&from_manifest, &source.join(MANIFEST_FILE_NAME)).unwrap();
    assert_discoverable_user_plugin(&from_manifest, "example");
}

#[test]
fn bare_wasm_without_a_manifest_is_rejected_and_nothing_is_installed() {
    let dir = tempdir().unwrap();
    let lone = dir.path().join("lone");
    std::fs::create_dir_all(&lone).unwrap();
    std::fs::write(lone.join("bare.wasm"), ENTRY_WASM_BYTES).unwrap();
    let user_dir = dir.path().join("user-plugins");
    let error = install_user_plugin(&user_dir, &lone.join("bare.wasm")).unwrap_err();
    assert!(error.to_string().contains(MANIFEST_FILE_NAME), "{error}");
    assert!(PluginRegistry::discover(None, Some(&user_dir))
        .all()
        .is_empty());
}

#[test]
fn picked_wasm_that_is_not_the_manifest_entry_is_rejected() {
    let dir = tempdir().unwrap();
    let source = write_source_plugin(dir.path(), "example");
    std::fs::write(source.join("other.wasm"), ENTRY_WASM_BYTES).unwrap();
    let user_dir = dir.path().join("user-plugins");
    assert!(install_user_plugin(&user_dir, &source.join("other.wasm")).is_err());
    assert!(!user_dir.join("example").exists());
}

#[test]
fn reinstalling_replaces_the_previous_version_in_place() {
    let dir = tempdir().unwrap();
    let source = write_source_plugin(dir.path(), "example");
    let user_dir = dir.path().join("user-plugins");
    install_user_plugin(&user_dir, &source).unwrap();
    std::fs::write(user_dir.join("example").join("stale.txt"), b"old").unwrap();
    install_user_plugin(&user_dir, &source).unwrap();
    assert!(!user_dir.join("example").join("stale.txt").exists());
    assert_discoverable_user_plugin(&user_dir, "example");
}
