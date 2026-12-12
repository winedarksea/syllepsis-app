use super::*;
use crate::model::ObjectType;

fn note() -> Note {
    let mut n = Note::new(ObjectType::Note, "Breaker safety", "syllepsis_001");
    n.summary = "Turn off power first".into();
    n.body = "Always switch off the breaker %%hidden%% before working.".into();
    n
}

fn style_card() -> PromptStyleCard {
    PromptStyleCard {
        id: "builtin:test".into(),
        name: "Plainspoken".into(),
        short_description: "Direct, practical prose.".into(),
        verbosity: "succinct".into(),
        perspective: "second_person".into(),
        reading_level: "accessible".into(),
        voice: "active".into(),
        patterns: vec!["Short sentences.".into()],
        exemplars: vec!["Do the next clear thing.".into()],
    }
}

/// The text between `<tag…>` and `</tag>`, asserting the tag is opened and closed exactly once.
fn tag_content<'a>(user: &'a str, tag: &str) -> &'a str {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    assert_eq!(user.matches(&open).count(), 1, "<{tag}> once in {user}");
    assert_eq!(user.matches(&close).count(), 1, "</{tag}> once in {user}");
    let start = user.find(&open).unwrap() + open.len();
    let end = user.find(&close).unwrap();
    user[start..end].trim_matches('\n')
}

#[test]
fn note_tasks_tag_title_summary_and_the_comment_stripped_body_last() {
    for task in [
        LlmTask::Summarize,
        LlmTask::FactCheck,
        LlmTask::DevilsAdvocate,
        LlmTask::CategorySuggest,
    ] {
        let (_system, user) = build(task, &note(), &[]);
        assert_eq!(tag_content(&user, "note_title"), "Breaker safety");
        assert_eq!(tag_content(&user, "note_summary"), "Turn off power first");
        assert_eq!(
            tag_content(&user, "note_body"),
            "Always switch off the breaker  before working."
        );
        assert!(user.ends_with("</note_body>"), "{task:?}: source last");
        assert!(!user.contains("hidden"), "comments must be stripped");
    }
}

#[test]
fn blank_optional_fields_are_left_out_and_the_source_tag_stays() {
    let mut bare = Note::new(ObjectType::Note, " ", "syllepsis_001");
    bare.body = "  ".into();
    let (_system, user) = build(LlmTask::Summarize, &bare, &[]);
    assert_eq!(user, "<note_body>\n\n</note_body>");
    let (_system, user) = build(LlmTask::Grammar, &bare, &[]);
    assert_eq!(user, "<text_to_revise>\n\n</text_to_revise>");
}

#[test]
fn category_suggest_offers_existing_and_current_categories() {
    let mut categorised = note();
    categorised.categories = vec!["safety".into()];
    let known = vec!["electrical".to_string(), "safety".to_string()];
    let (system, user) = build(LlmTask::CategorySuggest, &categorised, &known);
    assert!(system.contains("separated by commas"));
    assert_eq!(
        tag_content(&user, "existing_categories"),
        "electrical, safety"
    );
    assert_eq!(tag_content(&user, "current_categories"), "safety");
}

#[test]
fn summary_variants_send_a_self_describing_format_and_plain_sends_none() {
    let (_system, plain) = build(LlmTask::Summarize, &note(), &[]);
    assert!(!plain.contains("<summary_format>"));
    let options = LlmTaskOptions {
        summary_variant: SummaryVariant::Acrostic,
        ..Default::default()
    };
    let (_system, user) = build_with_options(LlmTask::Summarize, &note(), &[], &options, None);
    assert!(tag_content(&user, "summary_format").contains("acrostic"));
    assert!(user.starts_with("<summary_format>"), "controls come first");
}

#[test]
fn grammar_and_rewrite_send_only_the_body_as_the_text_to_revise() {
    for task in [LlmTask::Grammar, LlmTask::Rewrite] {
        let (system, user) = build(task, &note(), &[]);
        assert_eq!(
            tag_content(&user, "text_to_revise"),
            "Always switch off the breaker  before working.",
            "{task:?}"
        );
        assert_eq!(
            tag_content(&user, "context"),
            "Title: Breaker safety\nSummary: Turn off power first"
        );
        assert!(user.ends_with("</text_to_revise>"));
        assert!(system.contains("<text_to_revise>"));
        assert!(!user.contains("hidden"));
    }
}

#[test]
fn rewrite_style_instructions_order_simplify_run_overrides_then_card() {
    let options = LlmTaskOptions {
        style_card: Some(style_card()),
        style_overrides: Some("Prefer bullet-like paragraphs.".into()),
        rewrite_mode: RewriteMode::Simplify,
        ..Default::default()
    };
    let (_system, user) = build_with_options(LlmTask::Rewrite, &note(), &[], &options, None);
    let style = tag_content(&user, "style_instructions");
    let simplify_at = style.find("Simplify").unwrap();
    let run_at = style.find("Prefer bullet-like paragraphs.").unwrap();
    let card_at = style.find("Plainspoken").unwrap();
    assert!(simplify_at < run_at && run_at < card_at, "{style}");
    assert!(style.contains("Short sentences."));
    assert!(style.contains("expression only"));
    assert!(style.contains("Do the next clear thing."));
    assert!(user.find("<style_instructions>") < user.find("<text_to_revise>"));
}

#[test]
fn grammar_ignores_style_options_and_generate_ignores_simplify() {
    let options = LlmTaskOptions {
        style_card: Some(style_card()),
        rewrite_mode: RewriteMode::Simplify,
        ..Default::default()
    };
    let (_system, grammar) = build_with_options(LlmTask::Grammar, &note(), &[], &options, None);
    assert!(!grammar.contains("<style_instructions>"));
    let (_system, generate) =
        build_with_options(LlmTask::GenerateFromSummary, &note(), &[], &options, None);
    let style = tag_content(&generate, "style_instructions");
    assert!(style.contains("Plainspoken"));
    assert!(!style.contains("Simplify"));
}

#[test]
fn generate_from_summary_uses_title_and_summary_without_body() {
    let (_system, user) = build(LlmTask::GenerateFromSummary, &note(), &[]);
    assert_eq!(tag_content(&user, "note_title"), "Breaker safety");
    assert_eq!(tag_content(&user, "note_summary"), "Turn off power first");
    assert!(!user.contains("switch off the breaker"));
}

#[test]
fn import_split_keeps_comments_and_sends_heading_categories_and_run_instructions() {
    let options = LlmTaskOptions {
        style_overrides: Some("Keep every measurement exactly as written.".into()),
        ..Default::default()
    };
    let known = vec!["electrical".to_string(), "garden".to_string()];
    let (system, user) = build_with_options(LlmTask::ImportSplit, &note(), &known, &options, None);
    assert!(system.contains("JSON array"));
    assert_eq!(tag_content(&user, "section_heading"), "Breaker safety");
    assert_eq!(
        tag_content(&user, "existing_categories"),
        "electrical, garden"
    );
    assert_eq!(
        tag_content(&user, "run_instructions"),
        "Keep every measurement exactly as written."
    );
    assert_eq!(
        tag_content(&user, "source_text"),
        "Always switch off the breaker %%hidden%% before working."
    );
}

#[test]
fn import_split_without_a_heading_sends_no_heading_tag() {
    let mut chunk = note();
    chunk.title.clear();
    let (_system, user) = build(LlmTask::ImportSplit, &chunk, &[]);
    assert!(!user.contains("<section_heading>"));
    assert!(user.starts_with("<source_text>"));
}

#[test]
fn every_default_prompt_names_the_tags_its_user_turn_uses() {
    for (task, tag) in [
        (LlmTask::Summarize, "<note_body>"),
        (LlmTask::Grammar, "<text_to_revise>"),
        (LlmTask::Rewrite, "<text_to_revise>"),
        (LlmTask::CategorySuggest, "<existing_categories>"),
        (LlmTask::GenerateFromSummary, "<note_summary>"),
        (LlmTask::ImportSplit, "<source_text>"),
        (LlmTask::Unify, "<target_note>"),
    ] {
        assert!(default_system_prompt(task).contains(tag), "{task:?}");
    }
    assert!(default_system_prompt(LlmTask::FactCheck).contains("notes: |"));
}

#[test]
fn non_blank_override_replaces_the_whole_system_prompt() {
    let custom = "Summarize as a haiku. Output only the haiku.";
    let (system, user) = build_with_options(
        LlmTask::Summarize,
        &note(),
        &[],
        &LlmTaskOptions::default(),
        Some(custom),
    );
    assert_eq!(system, custom);
    assert!(
        user.contains("Breaker safety"),
        "the note text is still sent"
    );
}

#[test]
fn blank_or_missing_override_falls_back_to_the_default_prompt() {
    for blank_override in [None, Some(""), Some("  \n\t ")] {
        let (system, _user) = build_with_options(
            LlmTask::FactCheck,
            &note(),
            &[],
            &LlmTaskOptions::default(),
            blank_override,
        );
        assert_eq!(system, default_system_prompt(LlmTask::FactCheck));
    }
}
