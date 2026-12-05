//! Plugin commands accept only webview paths the user picked in a dialog.

use tempfile::tempdir;

use super::*;

const PLUGIN_MANIFEST_JSON: &str = r#"{"format":"syllepsis_plugin_001","id":"example","name":"Example Plugin","version":"1","kind":"import_source","entry_wasm":"entry.wasm"}"#;

fn write_built_plugin(root: &Path) -> PathBuf {
    let dir = root.join("example-build");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("entry.wasm"), b"\0asm\x01\0\0\0").unwrap();
    std::fs::write(dir.join("plugin.json"), PLUGIN_MANIFEST_JSON).unwrap();
    dir.join("entry.wasm")
}

#[test]
fn install_refuses_an_unpicked_wasm_and_installs_nothing() {
    let dir = tempdir().unwrap();
    let wasm = write_built_plugin(dir.path());
    let user_dir = dir.path().join("user-plugins");
    let allowlist = PickedFileAllowlist::default();

    let error = install_picked_plugin(&allowlist, &user_dir, wasm.to_str().unwrap()).unwrap_err();

    assert!(error.contains("not chosen in a file dialog"), "{error}");
    assert!(!user_dir.exists());
}

#[test]
fn install_of_a_picked_wasm_lands_in_the_discovered_layout() {
    let dir = tempdir().unwrap();
    let wasm = write_built_plugin(dir.path());
    let user_dir = dir.path().join("user-plugins");
    let allowlist = PickedFileAllowlist::default();
    allowlist.record_picked_path(&wasm);

    let name = install_picked_plugin(&allowlist, &user_dir, wasm.to_str().unwrap()).unwrap();

    assert_eq!(name, "Example Plugin");
    let registry = PluginRegistry::discover(None, Some(&user_dir));
    assert!(registry.get("example").is_some());
}

#[cfg(not(target_os = "android"))]
#[test]
fn plugin_import_refuses_an_unpicked_file() {
    let dir = tempdir().unwrap();
    let secret = dir.path().join("secret.pdf");
    std::fs::write(&secret, b"do not leak").unwrap();
    let allowlist = PickedFileAllowlist::default();

    let error = read_picked_plugin_import_file(&allowlist, secret.to_str().unwrap()).unwrap_err();
    assert!(error.contains("not chosen in a file dialog"), "{error}");

    allowlist.record_picked_path(&secret);
    assert_eq!(
        read_picked_plugin_import_file(&allowlist, secret.to_str().unwrap()).unwrap(),
        b"do not leak"
    );
}
