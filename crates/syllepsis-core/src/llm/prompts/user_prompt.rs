//! The user turn: each control and each piece of note text in its own tag, controls first and the
//! source last. Note text goes in verbatim, not entity-escaped: a body-replacing reply is written
//! back as returned, so escaped input would come back escaped. The tags are a clarity aid for the
//! model; the proposal and review flow remains the safety boundary.
//!
//! An optional field that is blank is left out whole, so a tag is never opened without closing.
//! The source tag of each task is always present, even when empty.

use super::{LlmTaskOptions, PromptStyleCard, RewriteMode, SummaryVariant};
use crate::llm::task::LlmTask;
use crate::markdown::dialect::strip_comments;
use crate::model::Note;

const MNEMONIC_SUMMARY_FORMAT: &str = "Write the summary as a compact mnemonic that helps the \
     user remember the note's main point.";
const ACROSTIC_SUMMARY_FORMAT: &str = "Write the summary as a short acrostic: one short line \
     each, with the first letters of the lines spelling a memorable cue word for the note's main \
     point.";
const SIMPLIFY_INSTRUCTION: &str = "Simplify: remove obvious redundancy and make the note easier \
     to scan without losing meaning.";
const EXEMPLARS_HEADING: &str = "Style exemplars (they show expression only; none of their facts, \
     names or subject matter belong in the note):";
const EXEMPLAR_SEPARATOR: &str = "\n---\n";

/// Accumulates tagged sections separated by blank lines.
#[derive(Default)]
struct TaggedSections(Vec<String>);

impl TaggedSections {
    /// `<tag>value</tag>` on one line, skipped when `value` is blank.
    fn optional_inline(&mut self, tag: &str, value: &str) {
        let value = value.trim();
        if !value.is_empty() {
            self.0.push(format!("<{tag}>{value}</{tag}>"));
        }
    }

    /// `<tag>` block over several lines, skipped when `value` is blank.
    fn optional_block(&mut self, tag: &str, value: &str) {
        if !value.trim().is_empty() {
            self.required_block(tag, value);
        }
    }

    /// `<tag>` block, present even when `value` is blank (the task's source).
    fn required_block(&mut self, tag: &str, value: &str) {
        self.0
            .push(format!("<{tag}>\n{}\n</{tag}>", value.trim_matches('\n')));
    }

    fn finish(self) -> String {
        self.0.join("\n\n")
    }
}

pub(super) fn build_user_prompt(
    task: LlmTask,
    note: &Note,
    known_categories: &[String],
    options: &LlmTaskOptions,
) -> String {
    let mut sections = TaggedSections::default();
    match task {
        LlmTask::Summarize
        | LlmTask::FactCheck
        | LlmTask::DevilsAdvocate
        | LlmTask::CategorySuggest => {
            if task == LlmTask::Summarize {
                sections.optional_inline("summary_format", summary_format(options));
            }
            if task == LlmTask::CategorySuggest {
                sections.optional_inline("existing_categories", &known_categories.join(", "));
                sections.optional_inline("current_categories", &note.categories.join(", "));
            }
            push_title_and_summary(&mut sections, note);
            sections.required_block("note_body", strip_comments(&note.body).trim());
        }
        LlmTask::Grammar | LlmTask::Rewrite => {
            sections.optional_block("context", &context_lines(note));
            if task == LlmTask::Rewrite {
                let simplify = options.rewrite_mode == RewriteMode::Simplify;
                sections
                    .optional_block("style_instructions", &style_instructions(options, simplify));
            }
            sections.required_block("text_to_revise", strip_comments(&note.body).trim());
        }
        LlmTask::GenerateFromSummary => {
            sections.optional_block("style_instructions", &style_instructions(options, false));
            sections.optional_inline("note_title", &note.title);
            sections.required_block("note_summary", note.summary.trim());
        }
        LlmTask::ImportSplit => {
            // Comments stay: the import must copy every passage of the source, asides included.
            sections.optional_inline("section_heading", &note.title);
            sections.optional_inline("existing_categories", &known_categories.join(", "));
            sections.optional_block(
                "run_instructions",
                options.style_overrides.as_deref().unwrap_or(""),
            );
            sections.required_block("source_text", note.body.trim());
        }
        // The transient unify note's body is already the tagged, comment-stripped input
        // (`app::llm::unify::unify_input_body`).
        LlmTask::Unify => return note.body.clone(),
    }
    sections.finish()
}

fn push_title_and_summary(sections: &mut TaggedSections, note: &Note) {
    sections.optional_inline("note_title", &note.title);
    sections.optional_inline("note_summary", &note.summary);
}

/// Self-describing, so a book's own Summarize prompt still knows what the tag asks for.
fn summary_format(options: &LlmTaskOptions) -> &'static str {
    match options.summary_variant {
        SummaryVariant::Plain => "",
        SummaryVariant::Mnemonic => MNEMONIC_SUMMARY_FORMAT,
        SummaryVariant::Acrostic => ACROSTIC_SUMMARY_FORMAT,
    }
}

/// Title and summary as reference lines for the body-revision tasks.
fn context_lines(note: &Note) -> String {
    let mut lines = Vec::new();
    if !note.title.trim().is_empty() {
        lines.push(format!("Title: {}", note.title.trim()));
    }
    if !note.summary.trim().is_empty() {
        lines.push(format!("Summary: {}", note.summary.trim()));
    }
    lines.join("\n")
}

/// Simplify mode, run-specific instructions, then the style card: the order of precedence the
/// Rewrite and Generate prompts state.
fn style_instructions(options: &LlmTaskOptions, simplify: bool) -> String {
    let mut parts = Vec::new();
    if simplify {
        parts.push(SIMPLIFY_INSTRUCTION.to_string());
    }
    if let Some(overrides) = options.style_overrides.as_deref() {
        if !overrides.trim().is_empty() {
            parts.push(format!("Run-specific instructions:\n{}", overrides.trim()));
        }
    }
    if let Some(card) = &options.style_card {
        parts.push(style_card_text(card));
    }
    parts.join("\n\n")
}

fn style_card_text(card: &PromptStyleCard) -> String {
    let mut text = format!(
        "Style card \"{}\": {}\nVerbosity: {}\nPerspective: {}\nReading level: {}\nVoice: {}",
        card.name,
        card.short_description,
        card.verbosity,
        card.perspective,
        card.reading_level,
        card.voice
    );
    if !card.patterns.is_empty() {
        text.push_str("\nPatterns: ");
        text.push_str(&card.patterns.join("; "));
    }
    if !card.exemplars.is_empty() {
        text.push('\n');
        text.push_str(EXEMPLARS_HEADING);
        text.push('\n');
        text.push_str(&card.exemplars.join(EXEMPLAR_SEPARATOR));
    }
    text
}
