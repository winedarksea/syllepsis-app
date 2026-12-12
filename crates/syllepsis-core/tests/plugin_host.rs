//! End-to-end check that the built-in WASM plugins load and run through the host. Requires the
//! `extism` feature and the staged `.wasm` artifacts (`plugins/build.sh`); skips cleanly if the
//! dist directory hasn't been built so a plain `cargo test` doesn't fail on a missing build step.

#![cfg(feature = "extism")]

use std::collections::HashSet;
use std::path::PathBuf;

use syllepsis_core::app::plugin as app_plugin;
use syllepsis_core::app::text_import::{TextImportOptions, TextImportSplitMode};
use syllepsis_core::config::PluginSandboxConfig;
use syllepsis_core::plugin::{PluginHost, PluginRegistry};

fn dist_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/dist")
        .canonicalize()
        .ok()?;
    dir.is_dir().then_some(dir)
}

#[test]
fn syntax_highlight_plugin_renders_html() {
    let Some(dist) = dist_dir() else {
        eprintln!("skipping: plugins/dist not built (run plugins/build.sh)");
        return;
    };
    let registry = PluginRegistry::discover(Some(&dist), None);
    assert!(
        registry.get("syntax-highlight").is_some(),
        "syntax-highlight plugin should be discovered in {dist:?}"
    );
    let host = PluginHost::load(&registry, &PluginSandboxConfig::default());
    let disabled = HashSet::new();
    let html =
        app_plugin::run_render_plugin(&host, &registry, &disabled, "rust", "fn main() {}").unwrap();
    assert!(
        html.contains("tok-keyword"),
        "expected highlighted output, got: {html}"
    );
    assert!(html.contains("fn"));
    // The renderer escapes input — a script tag must not survive as a live tag.
    let danger =
        app_plugin::run_render_plugin(&host, &registry, &disabled, "rust", "<script>x</script>")
            .unwrap();
    assert!(
        !danger.contains("<script>"),
        "renderer must escape angle brackets"
    );
}

#[test]
fn pdf_import_plugin_executes_through_the_host() {
    let Some(dist) = dist_dir() else {
        eprintln!("skipping: plugins/dist not built (run plugins/build.sh)");
        return;
    };
    let registry = PluginRegistry::discover(Some(&dist), None);
    assert!(
        registry.get("pdf-import").is_some(),
        "pdf-import plugin should be discovered in {dist:?}"
    );
    let host = PluginHost::load(&registry, &PluginSandboxConfig::default());
    let disabled = HashSet::new();
    // Feeding non-PDF bytes proves the import call path runs the WASM (the plugin parses and
    // returns an error), which surfaces as a plugin error rather than panicking or hanging.
    let result = app_plugin::import_via_plugin(
        &host,
        &registry,
        &disabled,
        "pdf-import",
        b"not a pdf",
        &TextImportOptions::default(),
    );
    assert!(
        result.is_err(),
        "invalid PDF bytes should produce a plugin error"
    );
}

/// A minimal valid PDF with one Helvetica text line per page, xref offsets computed so lopdf
/// parses it without repair.
fn pdf_with_page_lines(page_lines: &[&str]) -> Vec<u8> {
    let page_count = page_lines.len();
    let font_object = 3;
    let first_page_object = 4;
    let mut objects: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {page_count} >>",
            (0..page_count)
                .map(|page| format!("{} 0 R", first_page_object + 2 * page))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    for (page, line) in page_lines.iter().enumerate() {
        let content_object = first_page_object + 2 * page + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 {font_object} 0 R >> >> /Contents {content_object} 0 R >>"
        ));
        let stream = format!("BT /F1 12 Tf 72 720 Td ({line}) Tj ET");
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ));
    }
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (position, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{body}\nendobj\n", position + 1));
    }
    let xref_offset = pdf.len();
    pdf.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objects.len() + 1
    ));
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        objects.len() + 1
    ));
    pdf.into_bytes()
}

#[test]
fn pdf_import_plugin_preview_items_carry_their_page_numbers() {
    let Some(dist) = dist_dir() else {
        eprintln!("skipping: plugins/dist not built (run plugins/build.sh)");
        return;
    };
    let registry = PluginRegistry::discover(Some(&dist), None);
    let host = PluginHost::load(&registry, &PluginSandboxConfig::default());
    let pdf = pdf_with_page_lines(&["Alpha finding on page one", "Beta result on page two"]);
    let options = TextImportOptions {
        split_mode: TextImportSplitMode::Paragraph,
        ..TextImportOptions::default()
    };
    let preview = app_plugin::import_via_plugin(
        &host,
        &registry,
        &HashSet::new(),
        "pdf-import",
        &pdf,
        &options,
    )
    .unwrap();
    let pages: Vec<(String, Option<u32>, Option<u32>)> = preview
        .items
        .iter()
        .map(|item| (item.body.clone(), item.page_start, item.page_end))
        .collect();
    assert_eq!(
        pages,
        vec![
            ("Alpha finding on page one".to_string(), Some(1), Some(1)),
            ("Beta result on page two".to_string(), Some(2), Some(2)),
        ],
        "warnings: {:?}",
        preview.warnings
    );
}
