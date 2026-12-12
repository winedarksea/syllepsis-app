//! Prompt templates: turning a note + task into the `(system, user)` pair of an [`LlmRequest`].
//!
//! Each task has a system prompt that fixes the model's role and—crucially—its *output
//! contract* (e.g. category suggestions must come back as a comma-separated list so the service
//! can parse them deterministically regardless of which provider answered). Keeping the wording
//! here, named and in one file, is the config-driven alternative to scattering prompt strings
//! through the logic.

use serde::{Deserialize, Serialize};

use crate::llm::task::LlmTask;
use crate::markdown::dialect::strip_comments;
use crate::model::Note;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum SummaryVariant {
    #[default]
    Plain,
    Mnemonic,
    Acrostic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum RewriteMode {
    #[default]
    Standard,
    Simplify,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptStyleCard {
    pub id: String,
    pub name: String,
    pub short_description: String,
    pub verbosity: String,
    pub perspective: String,
    pub reading_level: String,
    pub voice: String,
    pub patterns: Vec<String>,
    pub exemplars: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LlmTaskOptions {
    pub style_card_id: Option<String>,
    pub style_card: Option<PromptStyleCard>,
    pub style_overrides: Option<String>,
    pub summary_variant: SummaryVariant,
    pub rewrite_mode: RewriteMode,
    /// Lets the shell stop a local decode (cancel button or job timeout); never serialized.
    #[serde(skip)]
    pub cancellation: crate::llm::cancellation::LlmCancellationFlag,
}

/// Built-in system prompt per task (role + output contract). A book may replace it whole
/// (`LlmConfig::prompt_overrides`); Settings shows this text for "Restore default".
pub fn default_system_prompt(task: LlmTask) -> &'static str {
    match task {
        LlmTask::Summarize => {
            "You are a concise editor. Summarize the note in one or two plain sentences \
             capturing its single main point. Output only the summary."
        }
        LlmTask::FactCheck => {
            "You are a careful fact-checker. Identify any claims in the note that are dubious, \
             likely unsupported by scientific evidence, or incorrect. \
             A statement like, 'the bible says...' can be assessed on its factual alignment with the text, but a statement like 'God is real' would return FULL_FAILURE as it asserts as fact a point which is not empirically verified. \
             Respond ONLY in this exact YAML format:\n\
             assessment: STRONG_EVIDENCE\n\
             notes: <your plain-language explanation here>\n\n\
             The assessment field must be exactly one of:\n\
               STRONG_EVIDENCE – all claims are well-supported or uncontroversial\n\
               SOME_QUESTIONABLE_POINTS – minor issues found\n\
               MANY_QUESTIONABLE_POINTS – multiple significant issues found\n\
               FULL_FAILURE – the note is largely incorrect or unsupported\n\
               NO_CHECKABLE_CLAIMS – the text contains no factual claims (use sparingly; even narrative may have checkable facts)\n\
             The notes field is your explanation. If nothing is questionable, say so in notes."
        }
        LlmTask::DevilsAdvocate => {
            "You are a sharp devil's advocate. Give the strongest good-faith counter-argument \
             to the note's position. Be specific and fair."
        }
        LlmTask::Grammar => {
            "You are a copy editor. Return the text to revise with grammar, spelling, and clarity \
             fixed, preserving meaning, voice, markdown formatting, and any #tags or @refs. \
             Output only the revised text: never repeat the title, summary, or context lines."
        }
        LlmTask::CategorySuggest => {
            "You suggest topical categories for a note. Output a comma-separated list of 1-5 \
             short lowercase tag names (no spaces, no # prefix) and nothing else."
        }
        LlmTask::Rewrite => {
            "You are a skilled writer. Rewrite the text to revise so it reads clearly and well while \
             preserving its substance and any #tags or @refs. Output only the rewritten text in valid \
             markdown: never repeat the title, summary, or context lines."
        }
        LlmTask::GenerateFromSummary => {
            "You are a skilled writer. Generate a complete note body from the note's title and \
             summary. Preserve any #tags or @refs already present. Output only the generated body in valid markdown text."
        }
        LlmTask::ImportSplit => {
            "You split imported text into small, focused notes. Respond with ONLY a JSON array, \
             no commentary, where each element is an object: \
             {\"title\": string of at most 72 characters, \"body\": markdown string, \
             \"categories\": array of 1-3 short lowercase tag names}. \
             Preserve the original wording and every detail of the source text; split it, do not \
             summarize or paraphrase. Prefer many small focused notes over few large ones."
        }
        LlmTask::Unify => {
            "You merge several notes about the same idea into one note body. Keep every distinct \
             point, fact, example and source from all of the notes, and say each only once. \
             Follow the target note's voice and structure where you can. Preserve markdown \
             formatting, links, #tags and @refs. Output only the merged body in valid markdown: \
             never add a title line, a summary line, labels such as 'Target note', or commentary."
        }
    }
}

/// The system prompt actually sent: a non-blank book override replaces the default whole, since
/// the user owns the entire wording. A blank override (e.g. a textarea cleared by mistake) would
/// send the model no role or output contract at all, so it falls back to the default.
pub fn resolve_system_prompt(task: LlmTask, system_prompt_override: Option<&str>) -> String {
    match system_prompt_override {
        Some(override_text) if !override_text.trim().is_empty() => override_text.to_string(),
        _ => default_system_prompt(task).to_string(),
    }
}

/// The note text the model reasons over: title, summary, and body with comments removed.
fn note_text(note: &Note) -> String {
    let mut parts = Vec::new();
    if !note.title.trim().is_empty() {
        parts.push(format!("Title: {}", note.title));
    }
    if !note.summary.trim().is_empty() {
        parts.push(format!("Summary: {}", note.summary));
    }
    let body = strip_comments(&note.body);
    if !body.trim().is_empty() {
        parts.push(body.trim().to_string());
    }
    parts.join("\n\n")
}

/// Labels separating the reference-only context from the text a Grammar/Rewrite reply replaces.
/// The reply overwrites the body verbatim, so title/summary must never sit inside that text.
const BODY_REVISION_CONTEXT_LABEL: &str =
    "Context about the note (for reference only; do not include it in your reply):";
const BODY_REVISION_TEXT_LABEL: &str = "Text to revise (your reply replaces exactly this text):";

/// The user prompt for body-replacing tasks that read the body: title/summary go in a separate,
/// clearly-labelled context section, and only the comment-stripped body is the text to revise.
fn body_revision_text(note: &Note) -> String {
    let mut context = Vec::new();
    if !note.title.trim().is_empty() {
        context.push(format!("Title: {}", note.title));
    }
    if !note.summary.trim().is_empty() {
        context.push(format!("Summary: {}", note.summary));
    }
    let mut user = String::new();
    if !context.is_empty() {
        user.push_str(BODY_REVISION_CONTEXT_LABEL);
        user.push('\n');
        user.push_str(&context.join("\n"));
        user.push_str("\n\n");
    }
    user.push_str(BODY_REVISION_TEXT_LABEL);
    user.push('\n');
    user.push_str(strip_comments(&note.body).trim());
    user
}

/// Build the `(system, user)` prompt pair for `task` over `note`. For category suggestion the
/// book's existing categories are offered so the model can reuse them instead of inventing
/// near-duplicates.
pub fn build(task: LlmTask, note: &Note, known_categories: &[String]) -> (String, String) {
    build_with_options(
        task,
        note,
        known_categories,
        &LlmTaskOptions::default(),
        None,
    )
}

/// `system_prompt_override` is the book's override for `task` (see [`resolve_system_prompt`]).
/// It replaces only the system prompt: the user prompt (note text, known categories, style
/// card, per-run options) is still assembled here, so an override cannot drop the note itself.
pub fn build_with_options(
    task: LlmTask,
    note: &Note,
    known_categories: &[String],
    options: &LlmTaskOptions,
    system_prompt_override: Option<&str>,
) -> (String, String) {
    let system = resolve_system_prompt(task, system_prompt_override);
    let mut user = if matches!(task, LlmTask::Grammar | LlmTask::Rewrite) {
        body_revision_text(note)
    } else if task == LlmTask::GenerateFromSummary {
        let mut parts = Vec::new();
        if !note.title.trim().is_empty() {
            parts.push(format!("Title: {}", note.title));
        }
        if !note.summary.trim().is_empty() {
            parts.push(format!("Summary: {}", note.summary));
        }
        parts.join("\n\n")
    } else if task == LlmTask::Unify {
        // The transient unify note's body is already the labelled, comment-stripped input
        // (`app::llm::unify::unify_input_note`).
        note.body.clone()
    } else {
        note_text(note)
    };

    if matches!(task, LlmTask::CategorySuggest | LlmTask::ImportSplit)
        && !known_categories.is_empty()
    {
        user.push_str("\n\nExisting categories to prefer when relevant: ");
        user.push_str(&known_categories.join(", "));
    }

    append_task_options(&mut user, task, options);

    (system, user)
}

fn append_task_options(user: &mut String, task: LlmTask, options: &LlmTaskOptions) {
    // Import splitting reuses the style_overrides slot as a free-form per-run prompt override.
    if task == LlmTask::ImportSplit {
        if let Some(overrides) = &options.style_overrides {
            if !overrides.trim().is_empty() {
                user.push_str("\n\nAdditional instructions for this run:\n");
                user.push_str(overrides.trim());
            }
        }
        return;
    }

    if task == LlmTask::Summarize {
        match options.summary_variant {
            SummaryVariant::Plain => {}
            SummaryVariant::Mnemonic => user.push_str(
                "\n\nSummary format: include a compact mnemonic that helps the user remember the note.",
            ),
            SummaryVariant::Acrostic => user.push_str(
                "\n\nSummary format: use a short acrostic where the first letters form a memorable cue.",
            ),
        }
    }

    if matches!(task, LlmTask::Rewrite | LlmTask::GenerateFromSummary) {
        if options.rewrite_mode == RewriteMode::Simplify {
            user.push_str(
                "\n\nRewrite mode: simplify. Remove obvious redundancy and make the note easier to scan without losing meaning.",
            );
        }
        if let Some(card) = &options.style_card {
            user.push_str("\n\nStyle card to follow:");
            user.push_str(&format!(
                "\nName: {}\nDescription: {}\nVerbosity: {}\nPerspective: {}\nReading level: {}\nVoice: {}",
                card.name,
                card.short_description,
                card.verbosity,
                card.perspective,
                card.reading_level,
                card.voice
            ));
            if !card.patterns.is_empty() {
                user.push_str("\nPatterns: ");
                user.push_str(&card.patterns.join("; "));
            }
            if !card.exemplars.is_empty() {
                user.push_str("\nExemplars: ");
                user.push_str(&card.exemplars.join("\n---\n"));
            }
        }
        if let Some(overrides) = &options.style_overrides {
            if !overrides.trim().is_empty() {
                user.push_str("\n\nStyle overrides for this run:\n");
                user.push_str(overrides.trim());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ObjectType;

    fn note() -> Note {
        let mut n = Note::new(ObjectType::Note, "Breaker safety", "syllepsis_001");
        n.summary = "Turn off power first".into();
        n.body = "Always switch off the breaker %%hidden%% before working.".into();
        n
    }

    #[test]
    fn includes_title_summary_and_strips_comments() {
        let (_sys, user) = build(LlmTask::Summarize, &note(), &[]);
        assert!(user.contains("Breaker safety"));
        assert!(user.contains("Turn off power first"));
        assert!(user.contains("switch off the breaker"));
        assert!(
            !user.contains("hidden"),
            "comments must be stripped from prompts"
        );
    }

    #[test]
    fn category_suggest_offers_existing_categories() {
        let cats = vec!["electrical".to_string(), "safety".to_string()];
        let (sys, user) = build(LlmTask::CategorySuggest, &note(), &cats);
        assert!(sys.contains("comma-separated"));
        assert!(user.contains("electrical, safety"));
    }

    #[test]
    fn rewrite_prompt_includes_style_card_and_overrides() {
        let options = LlmTaskOptions {
            style_card: Some(PromptStyleCard {
                id: "builtin:test".into(),
                name: "Plainspoken".into(),
                short_description: "Direct, practical prose.".into(),
                verbosity: "succinct".into(),
                perspective: "second_person".into(),
                reading_level: "accessible".into(),
                voice: "active".into(),
                patterns: vec!["Short sentences.".into()],
                exemplars: vec!["Do the next clear thing.".into()],
            }),
            style_overrides: Some("Prefer bullet-like paragraphs.".into()),
            rewrite_mode: RewriteMode::Simplify,
            ..Default::default()
        };
        let (_sys, user) = build_with_options(LlmTask::Rewrite, &note(), &[], &options, None);
        assert!(user.contains("Plainspoken"));
        assert!(user.contains("Short sentences."));
        assert!(user.contains("Prefer bullet-like paragraphs."));
        assert!(user.contains("simplify"));
    }

    #[test]
    fn import_split_prompt_fixes_json_contract_and_offers_categories() {
        let cats = vec!["electrical".to_string(), "garden".to_string()];
        let (sys, user) = build(LlmTask::ImportSplit, &note(), &cats);
        assert!(sys.contains("ONLY a JSON array"));
        assert!(sys.contains("\"title\""));
        assert!(sys.contains("do not summarize"));
        assert!(user.contains("Existing categories to prefer when relevant: electrical, garden"));
    }

    #[test]
    fn import_split_prompt_appends_per_run_override() {
        let options = LlmTaskOptions {
            style_overrides: Some("Keep every measurement exactly as written.".into()),
            ..Default::default()
        };
        let (_sys, user) = build_with_options(LlmTask::ImportSplit, &note(), &[], &options, None);
        assert!(user.contains("Additional instructions for this run:"));
        assert!(user.contains("Keep every measurement exactly as written."));
    }

    #[test]
    fn grammar_and_rewrite_send_only_the_body_as_the_text_to_revise() {
        for task in [LlmTask::Grammar, LlmTask::Rewrite] {
            let (system, user) = build(task, &note(), &[]);
            let (context, text_to_revise) = user
                .split_once(BODY_REVISION_TEXT_LABEL)
                .expect("the text to revise is labelled");
            assert_eq!(
                text_to_revise.trim(),
                "Always switch off the breaker  before working.",
                "{task:?}: only the comment-stripped body is revised"
            );
            assert!(!text_to_revise.contains("Title:"));
            assert!(!text_to_revise.contains("Summary:"));
            assert!(context.starts_with(BODY_REVISION_CONTEXT_LABEL));
            assert!(context.contains("Title: Breaker safety"));
            assert!(context.contains("Summary: Turn off power first"));
            assert!(system.contains("never repeat the title"));
            assert!(!user.contains("hidden"));
        }
    }

    #[test]
    fn body_revision_prompt_omits_the_context_section_when_title_and_summary_are_blank() {
        let mut bare = note();
        bare.title = " ".into();
        bare.summary.clear();
        let (_system, user) = build(LlmTask::Grammar, &bare, &[]);
        assert!(user.starts_with(BODY_REVISION_TEXT_LABEL));
        assert!(!user.contains(BODY_REVISION_CONTEXT_LABEL));
    }

    #[test]
    fn generate_from_summary_uses_summary_without_body() {
        let (_sys, user) = build_with_options(
            LlmTask::GenerateFromSummary,
            &note(),
            &[],
            &Default::default(),
            None,
        );
        assert!(user.contains("Turn off power first"));
        assert!(!user.contains("switch off the breaker"));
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
}
