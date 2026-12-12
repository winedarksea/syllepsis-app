//! Prompt eval tool: renders each LLM fixture into the exact prompt the app sends, then scores
//! model replies with the app's own reply consumers. Kept so prompt changes can be re-checked.
//!
//! ```text
//! cargo run -p syllepsis-core --example llm_prompt_eval -- render <fixtures_dir> <out_dir>
//! cargo run -p syllepsis-core --example llm_prompt_eval -- check <fixtures_dir> <replies_dir>
//! ```
//!
//! `render` writes `<case>.prompt.md` (system and user text). `check` reads `<case>.reply.txt`,
//! runs the consumer for the fixture's task and its mechanical expectations, prints a table, and
//! exits non-zero when any case fails. Judgment items (tone, unsupported additions) need reading.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use syllepsis_core::app::llm::protected_markup::protected_markup_changed;
use syllepsis_core::app::llm::unify::{unify_draft_body, unify_input_body};
use syllepsis_core::config::LlmCategoryReplyLimits;
use syllepsis_core::llm::import_split_reply::parse_import_split_response;
use syllepsis_core::llm::prompts::{build_with_options, LlmTaskOptions};
use syllepsis_core::llm::reply_fences::body_reply_without_wrapping_fence;
use syllepsis_core::llm::{parse_category_list, parse_fact_check_response, LlmTask};
use syllepsis_core::markdown::dialect::strip_comments;
use syllepsis_core::model::{Note, ObjectType};

const DIALECT_VERSION: &str = "syllepsis_001";

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FixtureNote {
    title: String,
    summary: String,
    body: String,
    categories: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Fixture {
    task: LlmTask,
    #[serde(flatten)]
    note: FixtureNote,
    #[serde(default)]
    known_categories: Vec<String>,
    #[serde(default)]
    options: LlmTaskOptions,
    /// Unify only: the notes folded into `note`.
    #[serde(default)]
    merge_sources: Vec<FixtureNote>,
    #[serde(default)]
    expect_unchanged: bool,
    #[serde(default)]
    must_contain: Vec<String>,
    #[serde(default)]
    must_not_contain: Vec<String>,
    #[serde(default)]
    expect_assessment_in: Vec<String>,
    /// Tags that must be among the parsed tags; an empty list means the reply parses to none.
    #[serde(default)]
    expect_parsed_tags: Option<Vec<String>>,
    #[serde(default)]
    max_chars: Option<usize>,
    #[serde(default)]
    expect_note_count: Option<usize>,
    /// Every non-blank source line appears in some note body, in source order.
    #[serde(default)]
    expect_source_coverage: bool,
}

fn to_note(fixture_note: &FixtureNote) -> Note {
    let mut note = Note::new(ObjectType::Note, &fixture_note.title, DIALECT_VERSION);
    note.summary = fixture_note.summary.clone();
    note.body = fixture_note.body.clone();
    note.categories = fixture_note.categories.clone();
    note
}

fn prompt_note(fixture: &Fixture) -> Note {
    let mut note = to_note(&fixture.note);
    if fixture.task == LlmTask::Unify {
        let sources: Vec<Note> = fixture.merge_sources.iter().map(to_note).collect();
        note.body = unify_input_body(&to_note(&fixture.note), &sources);
    }
    note
}

fn load_fixtures(dir: &Path) -> Result<Vec<(String, Fixture)>, Box<dyn std::error::Error>> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "yaml"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let case = path.file_stem().unwrap().to_string_lossy().to_string();
            let fixture: Fixture = serde_yaml::from_str(&fs::read_to_string(&path)?)
                .map_err(|error| format!("{case}: {error}"))?;
            Ok((case, fixture))
        })
        .collect()
}

fn render(fixtures_dir: &Path, out_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(out_dir)?;
    for (case, fixture) in load_fixtures(fixtures_dir)? {
        let (system, user) = build_with_options(
            fixture.task,
            &prompt_note(&fixture),
            &fixture.known_categories,
            &fixture.options,
            None,
        );
        let text = format!("# SYSTEM\n\n{system}\n\n# USER\n\n{user}\n");
        fs::write(out_dir.join(format!("{case}.prompt.md")), text)?;
    }
    Ok(())
}

/// What the app keeps from a reply, as text for the contain checks, or the consumer's error.
struct Consumed {
    text: String,
    assessment: Option<String>,
    tags: Vec<String>,
    note_bodies: Vec<String>,
}

fn consume(task: LlmTask, reply: &str, parent_body: &str) -> Result<Consumed, String> {
    let limits = LlmCategoryReplyLimits::default();
    let mut consumed = Consumed {
        text: String::new(),
        assessment: None,
        tags: Vec::new(),
        note_bodies: Vec::new(),
    };
    match task {
        LlmTask::FactCheck => {
            let (assessment, notes) = parse_fact_check_response(reply);
            consumed.assessment = Some(format!("{assessment:?}"));
            consumed.text = notes;
        }
        LlmTask::CategorySuggest => {
            consumed.tags = parse_category_list(reply, &limits);
            consumed.text = consumed.tags.join(", ");
        }
        LlmTask::ImportSplit => {
            let notes = parse_import_split_response(reply, &limits)?;
            consumed.note_bodies = notes.iter().map(|note| note.body.clone()).collect();
            consumed.text = notes
                .iter()
                .map(|note| format!("{}\n{}", note.title, note.body))
                .collect::<Vec<_>>()
                .join("\n\n");
        }
        LlmTask::Unify => consumed.text = unify_draft_body(reply).map_err(|e| e.to_string())?,
        _ => consumed.text = body_reply_text(task, reply, parent_body),
    }
    Ok(consumed)
}

/// Body-replacing and annotation replies as the app stores them.
fn body_reply_text(task: LlmTask, reply: &str, parent_body: &str) -> String {
    if task.replaces_body() {
        body_reply_without_wrapping_fence(reply, parent_body)
    } else {
        reply.trim().to_string()
    }
}

/// The fixture's `expect_assessment_in` labels use the prompt's spelling (`FULL_FAILURE`).
fn assessment_matches(debug_name: &str, label: &str) -> bool {
    debug_name.eq_ignore_ascii_case(&label.replace('_', ""))
}

fn source_lines_in_order(source: &str, bodies: &[String]) -> Result<(), String> {
    let joined = bodies.join("\n");
    let mut cursor = 0;
    for line in source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        match joined[cursor..].find(line) {
            Some(offset) => cursor += offset + line.len(),
            None => return Err(format!("source line missing or out of order: {line:?}")),
        }
    }
    Ok(())
}

fn check_case(fixture: &Fixture, reply: &str) -> Vec<String> {
    let mut failures = Vec::new();
    let consumed = match consume(fixture.task, reply, &fixture.note.body) {
        Ok(consumed) => consumed,
        Err(error) => return vec![format!("consumer error: {error}")],
    };
    let original_body = strip_comments(&fixture.note.body);
    if matches!(fixture.task, LlmTask::Grammar | LlmTask::Rewrite)
        && protected_markup_changed(original_body.trim(), &consumed.text)
    {
        failures.push("protected markup changed".to_string());
    }
    if fixture.expect_unchanged && consumed.text.trim() != fixture.note.body.trim() {
        failures.push("body changed".to_string());
    }
    for needle in &fixture.must_contain {
        if !consumed.text.contains(needle.as_str()) {
            failures.push(format!("missing {needle:?}"));
        }
    }
    for needle in &fixture.must_not_contain {
        if consumed.text.contains(needle.as_str()) {
            failures.push(format!("contains {needle:?}"));
        }
    }
    if !fixture.expect_assessment_in.is_empty() {
        let assessment = consumed.assessment.clone().unwrap_or_default();
        if !fixture
            .expect_assessment_in
            .iter()
            .any(|label| assessment_matches(&assessment, label))
        {
            failures.push(format!("assessment {assessment}"));
        }
    }
    if let Some(expected_tags) = &fixture.expect_parsed_tags {
        if expected_tags.is_empty() && !consumed.tags.is_empty() {
            failures.push(format!("expected no tags, got {:?}", consumed.tags));
        }
        for tag in expected_tags {
            if !consumed.tags.contains(tag) {
                failures.push(format!("tag {tag:?} not in {:?}", consumed.tags));
            }
        }
    }
    if let Some(max_chars) = fixture.max_chars {
        let chars = consumed.text.chars().count();
        if chars > max_chars {
            failures.push(format!("{chars} chars > {max_chars}"));
        }
    }
    if let Some(count) = fixture.expect_note_count {
        if consumed.note_bodies.len() != count {
            failures.push(format!(
                "{} notes, expected {count}",
                consumed.note_bodies.len()
            ));
        }
    }
    if fixture.expect_source_coverage {
        if let Err(error) = source_lines_in_order(&fixture.note.body, &consumed.note_bodies) {
            failures.push(error);
        }
    }
    failures
}

fn check(fixtures_dir: &Path, replies_dir: &Path) -> Result<bool, Box<dyn std::error::Error>> {
    let mut all_passed = true;
    for (case, fixture) in load_fixtures(fixtures_dir)? {
        let reply_path = replies_dir.join(format!("{case}.reply.txt"));
        let Ok(reply) = fs::read_to_string(&reply_path) else {
            println!("SKIP  {case:<44} no reply");
            continue;
        };
        let failures = check_case(&fixture, &reply);
        if failures.is_empty() {
            println!("PASS  {case}");
        } else {
            all_passed = false;
            println!("FAIL  {case:<44} {}", failures.join("; "));
        }
    }
    Ok(all_passed)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [command, fixtures, out] if command == "render" => {
            render(Path::new(fixtures), Path::new(out))
        }
        [command, fixtures, replies] if command == "check" => {
            if !check(Path::new(fixtures), Path::new(replies))? {
                std::process::exit(1);
            }
            Ok(())
        }
        _ => {
            eprintln!("usage: llm_prompt_eval render|check <fixtures_dir> <out_or_replies_dir>");
            std::process::exit(2);
        }
    }
}
