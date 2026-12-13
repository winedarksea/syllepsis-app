//! Sandbox and capability-gating tests for [`super::PluginHost`]. Plugins are tiny hand-written
//! WAT modules (wasmtime accepts the text format), discovered through the real registry path so
//! the manifest → host wiring is what is under test.

use std::path::Path;
use std::time::{Duration, Instant};

use tempfile::tempdir;

use super::*;
use crate::app::commands;
use crate::plugin::manifest::{MANIFEST_FILE_NAME, PLUGIN_MANIFEST_FORMAT};

/// Copies `len` bytes at `offset` of the module's own memory into an Extism memory block.
const WAT_COPY_HELPER: &str = r#"
  (func $copy_to_extism (param $offset i32) (param $len i32) (result i64)
    (local $handle i64) (local $i i32)
    (local.set $handle (call $alloc (i64.extend_i32_u (local.get $len))))
    (block $done (loop $copy
      (br_if $done (i32.ge_u (local.get $i) (local.get $len)))
      (call $store_u8
        (i64.add (local.get $handle) (i64.extend_i32_u (local.get $i)))
        (i32.load8_u (i32.add (local.get $offset) (local.get $i))))
      (local.set $i (i32.add (local.get $i) (i32.const 1)))
      (br $copy)))
    (local.get $handle))
"#;

const WAT_ENV_IMPORTS: &str = r#"
  (import "extism:host/env" "alloc" (func $alloc (param i64) (result i64)))
  (import "extism:host/env" "store_u8" (func $store_u8 (param i64 i32)))
  (import "extism:host/env" "output_set" (func $output_set (param i64 i64)))
"#;

const CREATE_NOTE_PAYLOAD: &str = r#"{"title":"Written by plugin"}"#;
const IMPORT_OUTPUT_PAYLOAD: &str = r#"{"text":"ok"}"#;

/// A plugin whose `import` and `render` both call `create_note`; `import` then outputs `{"text":"ok"}`.
fn note_writing_plugin_wat() -> String {
    let payload_len = CREATE_NOTE_PAYLOAD.len();
    let output_offset = 256;
    let output_len = IMPORT_OUTPUT_PAYLOAD.len();
    let escaped_payload = CREATE_NOTE_PAYLOAD.replace('"', "\\\"");
    let escaped_output = IMPORT_OUTPUT_PAYLOAD.replace('"', "\\\"");
    format!(
        r#"(module
  {WAT_ENV_IMPORTS}
  (import "extism:host/user" "create_note" (func $create_note (param i64) (result i64)))
  (memory 1)
  (data (i32.const 0) "{escaped_payload}")
  (data (i32.const {output_offset}) "{escaped_output}")
  {WAT_COPY_HELPER}
  (func $write_note
    (drop (call $create_note (call $copy_to_extism (i32.const 0) (i32.const {payload_len})))))
  (func (export "import") (result i32)
    (call $write_note)
    (call $output_set
      (call $copy_to_extism (i32.const {output_offset}) (i32.const {output_len}))
      (i64.const {output_len}))
    (i32.const 0))
  (func (export "render") (result i32)
    (call $write_note)
    (i32.const 0))
)"#
    )
}

fn write_wat_plugin(root: &Path, id: &str, kind: &str, capabilities: &[&str], wat: &str) {
    let dir = root.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("entry.wat"), wat).unwrap();
    let capabilities_json = serde_json::to_string(capabilities).unwrap();
    std::fs::write(
        dir.join(MANIFEST_FILE_NAME),
        format!(
            r#"{{"format":"{PLUGIN_MANIFEST_FORMAT}","id":"{id}","name":"{id}","version":"1","kind":"{kind}","entry_wasm":"entry.wat","capabilities":{capabilities_json}}}"#
        ),
    )
    .unwrap();
}

fn note_count(book_root: &Path) -> usize {
    commands::list_notes(&Book::open(book_root).unwrap())
        .unwrap()
        .len()
}

struct HostWithBook {
    _dir: tempfile::TempDir,
    host: PluginHost,
    book_root: PathBuf,
}

fn host_with_open_book(
    id: &str,
    kind: &str,
    capabilities: &[&str],
    wat: &str,
    limits: &PluginSandboxConfig,
) -> HostWithBook {
    let dir = tempdir().unwrap();
    let plugins_dir = dir.path().join("plugins");
    write_wat_plugin(&plugins_dir, id, kind, capabilities, wat);
    let book_root = dir.path().join("book");
    Book::create(&book_root, "Book").unwrap();
    let registry = PluginRegistry::discover(Some(&plugins_dir), None);
    assert!(registry.get(id).is_some(), "test plugin must be discovered");
    let host = PluginHost::load(&registry, limits);
    host.set_book_root(Some(book_root.clone()));
    HostWithBook {
        _dir: dir,
        host,
        book_root,
    }
}

#[test]
fn plugin_without_note_write_capability_cannot_link_create_note() {
    let fixture = host_with_open_book(
        "undeclared-writer",
        "import_source",
        &[],
        &note_writing_plugin_wat(),
        &PluginSandboxConfig::default(),
    );
    assert!(
        !fixture.host.is_loaded("undeclared-writer"),
        "a plugin importing create_note without the capability must not instantiate"
    );
    assert!(fixture.host.run_import("undeclared-writer", b"").is_err());
    assert_eq!(note_count(&fixture.book_root), 0);
}

#[test]
fn confirmed_import_with_note_write_capability_can_create_note_and_permission_is_revoked_after() {
    let fixture = host_with_open_book(
        "declared-writer",
        "import_source",
        &[NOTE_WRITE_CAPABILITY],
        &note_writing_plugin_wat(),
        &PluginSandboxConfig::default(),
    );
    assert!(fixture.host.is_loaded("declared-writer"));
    assert_eq!(
        fixture
            .host
            .run_import_with_note_writes("declared-writer", b"")
            .unwrap()
            .text,
        "ok"
    );
    assert_eq!(note_count(&fixture.book_root), 1);

    // The permission is scoped to the import call: the same plugin's preview and render are refused.
    assert!(fixture.host.run_import("declared-writer", b"").is_err());
    let render_error = fixture
        .host
        .run_render("declared-writer", "text", "x")
        .unwrap_err()
        .to_string();
    assert!(
        render_error.contains("outside a confirmed import"),
        "unexpected error: {render_error}"
    );
    assert_eq!(note_count(&fixture.book_root), 1);
}

#[test]
fn import_preview_refuses_note_writes_even_with_capability() {
    let fixture = host_with_open_book(
        "previewed-writer",
        "import_source",
        &[NOTE_WRITE_CAPABILITY],
        &note_writing_plugin_wat(),
        &PluginSandboxConfig::default(),
    );
    let registry = PluginRegistry::discover(Some(&fixture._dir.path().join("plugins")), None);

    // The Note Importer previews on every file pick; re-picking or cancelling must leave no notes.
    for _ in 0..2 {
        let preview_error = crate::app::plugin::import_via_plugin(
            &fixture.host,
            &registry,
            &std::collections::HashSet::new(),
            "previewed-writer",
            b"",
            &crate::app::text_import::TextImportOptions::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            preview_error.contains("may not call create_note"),
            "unexpected error: {preview_error}"
        );
    }
    assert!(fixture.host.run_import("previewed-writer", b"").is_err());
    assert_eq!(note_count(&fixture.book_root), 0);
}

#[test]
fn render_hook_cannot_reach_note_writes_even_with_capability() {
    let fixture = host_with_open_book(
        "rendering-writer",
        "code_block_renderer",
        &[NOTE_WRITE_CAPABILITY],
        &note_writing_plugin_wat(),
        &PluginSandboxConfig::default(),
    );
    assert!(fixture.host.is_loaded("rendering-writer"));
    let render_error = fixture
        .host
        .run_render("rendering-writer", "text", "x")
        .unwrap_err()
        .to_string();
    assert!(
        render_error.contains("may not call create_note outside a confirmed import"),
        "unexpected error: {render_error}"
    );
    assert_eq!(note_count(&fixture.book_root), 0);
}

#[test]
fn sandboxed_extism_manifest_applies_timeout_per_kind_and_memory_cap_from_config() {
    let limits = PluginSandboxConfig {
        render_call_timeout_ms: 111,
        import_call_timeout_ms: 2_222,
        max_memory_pages: 33,
    };
    let render = sandboxed_extism_manifest(
        Wasm::data(Vec::new()),
        PluginKind::CodeBlockRenderer,
        &limits,
    );
    assert_eq!(render.timeout_ms, Some(111));
    assert_eq!(render.memory.max_pages, Some(33));
    let import =
        sandboxed_extism_manifest(Wasm::data(Vec::new()), PluginKind::ImportSource, &limits);
    assert_eq!(import.timeout_ms, Some(2_222));
    assert_eq!(import.memory.max_pages, Some(33));
}

#[test]
fn render_call_exceeding_timeout_is_interrupted() {
    let wat = r#"(module
  (func (export "render") (result i32)
    (loop $forever (br $forever))
    (i32.const 0)))"#;
    let limits = PluginSandboxConfig {
        render_call_timeout_ms: 200,
        ..PluginSandboxConfig::default()
    };
    let fixture = host_with_open_book("spinner", "code_block_renderer", &[], wat, &limits);
    let started = Instant::now();
    assert!(fixture.host.run_render("spinner", "text", "x").is_err());
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "timeout did not interrupt the plugin"
    );
}

/// `import` grows memory by 1024 pages (64 MiB) and outputs `{"text":"grew"}` on success; a
/// failed grow returns a non-zero code (a plugin error).
fn memory_growing_plugin_wat() -> String {
    let output = r#"{"text":"grew"}"#;
    let output_len = output.len();
    let escaped_output = output.replace('"', "\\\"");
    format!(
        r#"(module
  {WAT_ENV_IMPORTS}
  (memory 1)
  (data (i32.const 0) "{escaped_output}")
  {WAT_COPY_HELPER}
  (func (export "import") (result i32)
    (if (i32.eq (memory.grow (i32.const 1024)) (i32.const -1))
      (then (return (i32.const 1))))
    (call $output_set (call $copy_to_extism (i32.const 0) (i32.const {output_len}))
      (i64.const {output_len}))
    (i32.const 0))
)"#
    )
}

#[test]
fn memory_growth_beyond_configured_cap_fails_but_succeeds_within_it() {
    let tight_limits = PluginSandboxConfig {
        max_memory_pages: 64,
        ..PluginSandboxConfig::default()
    };
    let capped = host_with_open_book(
        "grower",
        "import_source",
        &[],
        &memory_growing_plugin_wat(),
        &tight_limits,
    );
    assert!(capped.host.run_import("grower", b"").is_err());

    let roomy = host_with_open_book(
        "grower",
        "import_source",
        &[],
        &memory_growing_plugin_wat(),
        &PluginSandboxConfig::default(),
    );
    let output = roomy.host.run_import("grower", b"").unwrap();
    assert_eq!(output.text, "grew");
    // A plugin built before page support outputs no `pages`; it still loads, with none.
    assert!(output.pages.is_empty());
}

/// `import` outputs `output_json` verbatim (no backslashes: WAT data strings would unescape them).
fn constant_import_plugin_wat(output_json: &str) -> String {
    let output_len = output_json.len();
    let escaped_output = output_json.replace('"', "\\\"");
    format!(
        r#"(module
  {WAT_ENV_IMPORTS}
  (memory 1)
  (data (i32.const 0) "{escaped_output}")
  {WAT_COPY_HELPER}
  (func (export "import") (result i32)
    (call $output_set (call $copy_to_extism (i32.const 0) (i32.const {output_len}))
      (i64.const {output_len}))
    (i32.const 0))
)"#
    )
}

#[test]
fn import_output_page_spans_reach_the_host() {
    let fixture = host_with_open_book(
        "paged",
        "import_source",
        &[],
        &constant_import_plugin_wat(
            r#"{"text":"one two","pages":[{"page_number":1,"start":0,"end":3},{"page_number":2,"start":4,"end":7}]}"#,
        ),
        &PluginSandboxConfig::default(),
    );
    let output = fixture.host.run_import("paged", b"").unwrap();
    assert_eq!(output.text, "one two");
    assert_eq!(
        output.pages,
        vec![
            SourcePageSpan {
                page_number: 1,
                start: 0,
                end: 3
            },
            SourcePageSpan {
                page_number: 2,
                start: 4,
                end: 7
            },
        ]
    );
}
