//! Regression tests: import preview must keep the user's source text. A leading horizontal rule
//! is not frontmatter unless its block is a YAML mapping, and outline bullets are not doubled.

use super::*;

fn options(mode: TextImportSplitMode) -> TextImportOptions {
    TextImportOptions {
        split_mode: mode,
        ..TextImportOptions::default()
    }
}

fn all_bodies(preview: &TextImportPreview) -> String {
    preview
        .items
        .iter()
        .map(|item| item.body.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn leading_horizontal_rule_around_prose_keeps_the_prose() {
    let input = "---\n\nIntro paragraph between two rules.\n\n---\n\nAfter the rule.";
    let preview = preview_text_import(input, &options(TextImportSplitMode::Paragraph));
    let bodies = all_bodies(&preview);
    assert!(
        bodies.contains("Intro paragraph between two rules."),
        "{bodies}"
    );
    assert!(bodies.contains("After the rule."));
    assert!(preview.frontmatter.is_none());
    // Prose between rules is not broken frontmatter, so no "could not be parsed" warning.
    assert!(preview.warnings.is_empty(), "{:?}", preview.warnings);
}

#[test]
fn leading_horizontal_rule_around_a_list_keeps_the_list() {
    let input = "---\n- first item\n- second item\n---\nAfter.";
    let preview = preview_text_import(input, &options(TextImportSplitMode::Paragraph));
    let bodies = all_bodies(&preview);
    assert!(bodies.contains("first item"), "{bodies}");
    assert!(bodies.contains("second item"));
    assert!(preview.frontmatter.is_none());
}

#[test]
fn empty_block_between_leading_rules_is_not_frontmatter() {
    let (frontmatter, body, warnings) = frontmatter::extract_frontmatter("---\n---\nText.");
    assert!(frontmatter.is_none());
    assert_eq!(body, "---\n---\nText.");
    assert!(warnings.is_empty());
}

#[test]
fn yaml_mapping_block_is_still_frontmatter() {
    let preview = preview_text_import(
        "---\nstatus: done\n---\nBody.",
        &options(TextImportSplitMode::Paragraph),
    );
    assert!(preview.frontmatter.is_some());
    assert_eq!(all_bodies(&preview), "Body.");
}

#[test]
fn outline_child_with_a_bullet_marker_is_not_double_bulleted() {
    let preview = preview_text_import(
        "Parent line\n\t- Only child\n",
        &options(TextImportSplitMode::Outline),
    );
    assert_eq!(preview.items.len(), 1);
    assert_eq!(preview.items[0].body, "Parent line\n- Only child");
}

#[test]
fn outline_loose_bulleted_lines_are_not_double_bulleted() {
    let preview = preview_text_import(
        "- first idea\n* second idea\n+ third idea\n",
        &options(TextImportSplitMode::Outline),
    );
    let bodies = all_bodies(&preview);
    assert!(!bodies.contains("- -"), "{bodies}");
    assert!(!bodies.contains("- *"), "{bodies}");
    assert!(!bodies.contains("- +"), "{bodies}");
    assert!(bodies.contains("- second idea"), "{bodies}");
}

#[test]
fn outline_section_children_with_bullets_keep_a_single_marker() {
    let preview = preview_text_import(
        "Section\n\t- child a\n\t\t- grandchild\n\t- child b\n",
        &options(TextImportSplitMode::Outline),
    );
    let bodies = all_bodies(&preview);
    assert!(!bodies.contains("- -"), "{bodies}");
    assert!(bodies.contains("- grandchild"), "{bodies}");
}
