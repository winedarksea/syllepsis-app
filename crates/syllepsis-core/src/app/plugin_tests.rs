//! `list_plugins` decides which plugins the importer may offer. The importer must never list a
//! plugin that cannot run here: disabled ones, non-import kinds, and every plugin on a platform
//! without a WASM host.

use std::collections::HashSet;

use tempfile::tempdir;

use super::*;
use crate::plugin::{PluginRegistry, PLUGIN_MANIFEST_FORMAT};

/// Writes `<root>/<id>/{plugin.json, entry.wasm}` in the layout discovery scans.
fn write_plugin(root: &std::path::Path, id: &str, kind: &str) {
    let dir = root.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("entry.wasm"), b"\0asm").unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        format!(
            r#"{{"format":"{PLUGIN_MANIFEST_FORMAT}","id":"{id}","name":"{id}","version":"1","kind":"{kind}","entry_wasm":"entry.wasm"}}"#
        ),
    )
    .unwrap();
}

fn descriptor_for<'a>(descriptors: &'a [PluginDescriptor], id: &str) -> &'a PluginDescriptor {
    descriptors.iter().find(|d| d.id == id).unwrap()
}

#[test]
fn enabled_import_source_is_importable_where_wasm_runs() {
    let dir = tempdir().unwrap();
    write_plugin(dir.path(), "pdf-import", "import_source");
    let registry = PluginRegistry::discover(Some(dir.path()), None);

    let descriptors = list_plugins(&registry, &HashSet::new(), true);

    assert!(descriptor_for(&descriptors, "pdf-import").can_import_here);
}

#[test]
fn disabled_import_source_is_listed_but_not_importable() {
    let dir = tempdir().unwrap();
    write_plugin(dir.path(), "pdf-import", "import_source");
    let registry = PluginRegistry::discover(Some(dir.path()), None);
    let disabled = HashSet::from(["pdf-import".to_string()]);

    let descriptors = list_plugins(&registry, &disabled, true);

    let descriptor = descriptor_for(&descriptors, "pdf-import");
    assert!(!descriptor.enabled);
    assert!(!descriptor.can_import_here);
}

#[test]
fn no_plugin_is_importable_on_a_platform_without_a_wasm_host() {
    let dir = tempdir().unwrap();
    write_plugin(dir.path(), "pdf-import", "import_source");
    let registry = PluginRegistry::discover(Some(dir.path()), None);

    let descriptors = list_plugins(&registry, &HashSet::new(), false);

    let descriptor = descriptor_for(&descriptors, "pdf-import");
    assert!(descriptor.enabled);
    assert!(!descriptor.can_import_here);
}

#[test]
fn non_import_kinds_are_never_importable() {
    let dir = tempdir().unwrap();
    write_plugin(dir.path(), "syntax-highlight", "code_block_renderer");
    let registry = PluginRegistry::discover(Some(dir.path()), None);

    let descriptors = list_plugins(&registry, &HashSet::new(), true);

    assert!(!descriptor_for(&descriptors, "syntax-highlight").can_import_here);
}
