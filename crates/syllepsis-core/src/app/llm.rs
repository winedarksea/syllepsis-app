//! Application command surface for the LLM features: report status, generate a proposal for a
//! note, and apply (accept) a proposal.
//!
//! Generation and acceptance are separate so the human stays in the loop (the commentary flow).
//! How a proposal is applied depends on its task: a summary fills the summary field, a
//! grammar/rewrite replaces the body (optionally archiving the old text as a commentary note), a
//! category suggestion merges tags, and a fact-check / devil's-advocate result is attached as a
//! linked commentary note rather than altering the original.

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::app::dto::NoteDto;
use crate::config::ModelRef;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::llm::prompts;
use crate::llm::prompts::LlmTaskOptions;
use crate::llm::selection::select_llm_provider;
use crate::llm::service::parse_category_list;
use crate::llm::{LlmService, LlmTask, Proposal};
use crate::model::Note;
use crate::onnx::{manifest, ModelCache};
use crate::storage::{Book, NoteStore};

/// A snapshot of the LLM configuration for the management UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmStatus {
    /// Active top-level provider name (e.g. `local`).
    pub provider: String,
    /// Whether the active provider performs real inference.
    pub live: bool,
    /// Whether LLM features are enabled in config.
    pub enabled: bool,
    /// Whether proposals are auto-accepted.
    pub auto_accept: bool,
}

/// How the UI should execute a routed task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmExecutionMode {
    /// LLM features are disabled at the book level.
    Disabled,
    /// Use the in-process bundled ONNX provider.
    Local,
    /// Use shell-owned cloud/local-server execution.
    Cloud,
    /// No configured model-backed route is currently runnable.
    Unavailable,
}

/// Effective route for one LLM task, including local model cache availability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmRouteStatus {
    pub task: LlmTask,
    pub provider: String,
    pub model: String,
    pub execution_mode: LlmExecutionMode,
    pub available: bool,
}

/// A prompt package for a shell-owned cloud/local-server provider call. Rust owns routing and
/// prompt construction so provider differences do not drift the task contracts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CloudLlmPrompt {
    pub target_note_id: String,
    pub task: LlmTask,
    pub provider: String,
    pub model: String,
    pub system: String,
    pub user: String,
    pub output_contract: String,
}

/// A cloud completion returned to Rust for wrapping into the shared proposal/acceptance flow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CloudLlmCompletion {
    pub target_note_id: String,
    pub task: LlmTask,
    pub provider: String,
    pub model: String,
    pub content: String,
    /// The provider stopped at its output-token limit, so `content` is incomplete.
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedLlmJobRequest {
    pub target_note_id: String,
    pub task: LlmTask,
    pub model_override: Option<ModelRef>,
    #[serde(default)]
    pub style_card_id: Option<String>,
    #[serde(default)]
    pub style_overrides: Option<String>,
    #[serde(default)]
    pub summary_variant: crate::llm::prompts::SummaryVariant,
    #[serde(default)]
    pub rewrite_mode: crate::llm::prompts::RewriteMode,
    #[serde(default)]
    pub store_result_as_commentary: bool,
    /// When set, the stored commentary result will have `approves_commentary_id` pointing at this
    /// proposal. Used to auto-link a fact-check to the proposal it evaluates.
    #[serde(default)]
    pub for_proposal_id: Option<String>,
}

impl QueuedLlmJobRequest {
    pub fn task_options(&self) -> LlmTaskOptions {
        LlmTaskOptions {
            style_card_id: self.style_card_id.clone(),
            style_overrides: self.style_overrides.clone(),
            summary_variant: self.summary_variant,
            rewrite_mode: self.rewrite_mode,
            store_result_as_commentary: self.store_result_as_commentary,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueuedLlmJobStatus {
    Queued,
    Running,
    Complete,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedLlmJobResult {
    pub job_id: String,
    pub status: QueuedLlmJobStatus,
    pub target_note_id: String,
    pub task: LlmTask,
    pub proposal: Option<Proposal>,
    #[serde(default)]
    pub commentary_id: Option<String>,
    pub error: Option<String>,
}

/// Build the LLM service for this book, selecting the configured ONNX local model.
fn service_for(book: &Book) -> CoreResult<LlmService> {
    let provider = select_llm_provider(book.models_root(), &book.config.llm)?;
    Ok(LlmService::new(provider, book.config.llm.routing.clone()))
}

/// Report the current LLM status.
pub fn llm_status(book: &Book) -> LlmStatus {
    LlmStatus {
        provider: if book.config.llm.enabled {
            book.config.llm.provider.clone()
        } else {
            "disabled".to_string()
        },
        live: book.config.llm.enabled
            && book.config.llm.provider == crate::llm::selection::LOCAL_PROVIDER
            && local_model_is_cached(book, &book.config.llm.local_model),
        enabled: book.config.llm.enabled,
        auto_accept: book.config.llm.auto_accept,
    }
}

/// Report the effective route for every supported task. This keeps the UI from guessing whether
/// an action should call local generation, cloud prompt handoff, or show a setup error.
pub fn llm_route_statuses(book: &Book) -> Vec<LlmRouteStatus> {
    LLM_TASKS
        .iter()
        .copied()
        .map(|task| {
            let model_ref = task.model_ref(&book.config.llm.routing).clone();
            let (execution_mode, available) = route_execution_mode(book, &model_ref);
            LlmRouteStatus {
                task,
                provider: model_ref.provider,
                model: model_ref.model,
                execution_mode,
                available,
            }
        })
        .collect()
}

/// Generate a proposal for `note_id` and `task`. Does not modify the note.
pub fn generate_proposal(book: &Book, note_id: &str, task: LlmTask) -> CoreResult<Proposal> {
    let service = service_for(book)?;
    generate_proposal_with_service(book, &service, note_id, task, None)
}

/// Prepare a routed prompt for a shell-owned cloud/local-server call. Local routes should use
/// [`generate_proposal`] so the built-in model stays centralized.
pub fn prepare_cloud_prompt(
    book: &Book,
    note_id: &str,
    task: LlmTask,
    model_override: Option<ModelRef>,
) -> CoreResult<CloudLlmPrompt> {
    prepare_cloud_prompt_with_options(
        book,
        note_id,
        task,
        model_override,
        &LlmTaskOptions::default(),
    )
}

pub fn prepare_cloud_prompt_with_options(
    book: &Book,
    note_id: &str,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> CoreResult<CloudLlmPrompt> {
    let note = book.store.read_note(&NoteId::parse(note_id)?)?;
    prepare_cloud_prompt_for_note_with_options(book, &note, task, model_override, options)
}

/// Prepare a routed cloud prompt for a note that is not stored in the book (e.g. a transient
/// note wrapping an import chunk). The stored-note path above delegates here after `read_note`.
pub fn prepare_cloud_prompt_for_note_with_options(
    book: &Book,
    note: &Note,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> CoreResult<CloudLlmPrompt> {
    let model_ref =
        model_override.unwrap_or_else(|| task.model_ref(&book.config.llm.routing).clone());
    reject_non_cloud_route(task, &model_ref)?;
    let known_categories = known_categories(book)?;
    let (system, user) = prompts::build_with_options(task, note, &known_categories, options);

    Ok(CloudLlmPrompt {
        target_note_id: note.id.to_string(),
        task,
        provider: model_ref.provider,
        model: model_ref.model,
        system,
        user,
        output_contract: output_contract(task).to_string(),
    })
}

/// Wrap external provider output into a normal proposal. This keeps acceptance, audit labels, and
/// commentary-note behavior identical across local and cloud providers.
pub fn proposal_from_cloud_completion(
    book: &Book,
    completion: CloudLlmCompletion,
) -> CoreResult<Proposal> {
    let target = NoteId::parse(&completion.target_note_id)?;
    book.store.read_note(&target)?;
    let model_ref = ModelRef::new(completion.provider, completion.model);
    reject_non_cloud_route(completion.task, &model_ref)?;
    let mut proposal = Proposal::new(target, completion.task, model_ref, completion.content, true);
    proposal.truncated = completion.truncated;
    Ok(proposal)
}

/// Generate a proposal using a caller-owned long-lived service. Tauri uses this path so the local
/// ONNX provider is loaded once and reused rather than rebuilt for every command.
pub fn generate_proposal_with_service(
    book: &Book,
    service: &LlmService,
    note_id: &str,
    task: LlmTask,
    model_override: Option<ModelRef>,
) -> CoreResult<Proposal> {
    generate_proposal_with_service_and_options(
        book,
        service,
        note_id,
        task,
        model_override,
        &LlmTaskOptions::default(),
    )
}

pub fn generate_proposal_with_service_and_options(
    book: &Book,
    service: &LlmService,
    note_id: &str,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> CoreResult<Proposal> {
    let note = book.store.read_note(&NoteId::parse(note_id)?)?;
    generate_proposal_for_note_with_service_and_options(
        book,
        service,
        &note,
        task,
        model_override,
        options,
    )
}

/// Generate a proposal for a note that is not stored in the book (e.g. a transient note wrapping
/// an import chunk). The stored-note path above delegates here after `read_note`.
pub fn generate_proposal_for_note_with_service_and_options(
    book: &Book,
    service: &LlmService,
    note: &Note,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> CoreResult<Proposal> {
    let known_categories = known_categories(book)?;
    match model_override {
        Some(model_ref) => service.generate_with_model_ref_and_options(
            task,
            model_ref,
            note,
            &known_categories,
            options,
        ),
        None => service.generate_with_options(task, note, &known_categories, options),
    }
}

fn known_categories(book: &Book) -> CoreResult<Vec<String>> {
    Ok(book
        .store
        .categories()?
        .into_iter()
        .map(|c| c.name)
        .collect())
}

fn reject_non_cloud_route(task: LlmTask, model_ref: &ModelRef) -> CoreResult<()> {
    if model_ref.provider == crate::llm::selection::LOCAL_PROVIDER {
        return Err(CoreError::Llm(format!(
            "task {} routes to provider {}, not a cloud provider",
            task.as_str(),
            model_ref.provider
        )));
    }
    if model_ref.provider == "offline" {
        return Err(CoreError::Llm(format!(
            "task {} routes to unsupported provider offline; configure local or cloud/server LLM routing",
            task.as_str()
        )));
    }
    Ok(())
}

const LLM_TASKS: [LlmTask; 8] = [
    LlmTask::Summarize,
    LlmTask::FactCheck,
    LlmTask::DevilsAdvocate,
    LlmTask::Grammar,
    LlmTask::CategorySuggest,
    LlmTask::Rewrite,
    LlmTask::GenerateFromSummary,
    LlmTask::ImportSplit,
];

fn route_execution_mode(book: &Book, model_ref: &ModelRef) -> (LlmExecutionMode, bool) {
    if !book.config.llm.enabled {
        return (LlmExecutionMode::Disabled, false);
    }
    if model_ref.provider == crate::llm::selection::LOCAL_PROVIDER {
        if local_model_is_cached(book, &model_ref.model) {
            (LlmExecutionMode::Local, true)
        } else {
            (LlmExecutionMode::Unavailable, false)
        }
    } else if model_ref.provider == "offline" {
        (LlmExecutionMode::Unavailable, false)
    } else {
        (LlmExecutionMode::Cloud, true)
    }
}

fn local_model_is_cached(book: &Book, model_id: &str) -> bool {
    let Some(models_root) = book.models_root() else {
        return false;
    };
    let Some(model_manifest) = manifest::builtin(model_id) else {
        return false;
    };
    ModelCache::new(models_root).is_cached(&model_manifest)
}

fn output_contract(task: LlmTask) -> &'static str {
    match task {
        LlmTask::Summarize => "plain_text_summary",
        LlmTask::FactCheck => "plain_text_fact_check",
        LlmTask::DevilsAdvocate => "plain_text_counterargument",
        LlmTask::Grammar => "plain_text_revised_body",
        LlmTask::CategorySuggest => "comma_separated_categories",
        LlmTask::Rewrite => "plain_text_rewritten_body",
        LlmTask::GenerateFromSummary => "plain_text_generated_body",
        LlmTask::ImportSplit => "json_import_notes",
    }
}

/// Apply a proposal to its target note. `store_old_as_commentary` only applies to body-replacing
/// tasks: when set, the pre-edit body is preserved as a linked commentary note before the
/// rewrite lands. `fact_check_passed` reports whether a passing fact-check accompanies the change,
/// which a [`FactCheckGate`](crate::model::metadata::LockMode::FactCheckGate)-locked note requires
/// before its body may be rewritten. Returns the updated target note.
///
/// Body-replacing tasks on a locked note are gated (privacy-security.md "Locked Files"): an
/// `UnlockDelay` lock holds the merge until the configured delay after the proposal was created,
/// and a `FactCheckGate` lock requires `fact_check_passed`. Non-body tasks (summaries, attached
/// fact-check / devil's-advocate commentary) are never gated — they do not touch the protected text.
pub fn accept_proposal(
    book: &Book,
    proposal: &Proposal,
    store_old_as_commentary: bool,
    fact_check_passed: bool,
) -> CoreResult<NoteDto> {
    let mut note = book.store.read_note(&proposal.target)?;

    match proposal.task {
        LlmTask::Summarize => {
            note.summary = proposal.content.clone();
        }
        LlmTask::Grammar | LlmTask::Rewrite | LlmTask::GenerateFromSummary => {
            crate::app::lifecycle::guard_locked_merge(
                &note,
                proposal.created_at,
                fact_check_passed,
                &book.config.privacy,
                Utc::now(),
            )?;
            if store_old_as_commentary && !note.body.trim().is_empty() {
                crate::app::commentary::create_previous_version_commentary(
                    book,
                    &note,
                    &note.body.clone(),
                )?;
            }
            note.body = proposal.content.clone();
            note.metadata.authorship.ai_generated = true;
        }
        LlmTask::CategorySuggest => {
            for tag in parse_category_list(&proposal.content) {
                if !note.categories.contains(&tag) {
                    note.categories.push(tag);
                }
            }
        }
        LlmTask::FactCheck | LlmTask::DevilsAdvocate => {
            crate::app::commentary::create_proposal_commentary(book, proposal, None, None)?;
        }
        // Import-split proposals are reviewed and committed by the text-import flow, never
        // applied to an existing note.
        LlmTask::ImportSplit => {
            return Err(CoreError::Llm(
                "import_split proposals are committed through the text import flow".to_string(),
            ));
        }
    }

    note.metadata.dates.updated = Utc::now();
    book.save_note(&note)?;
    Ok(NoteDto::from_note(&note))
}

pub fn create_proposal_commentary(
    book: &Book,
    proposal: &Proposal,
    job_id: &str,
    _options: &LlmTaskOptions,
    approves_commentary_id: Option<&crate::id::NoteId>,
) -> CoreResult<NoteDto> {
    crate::app::commentary::create_proposal_commentary(
        book,
        proposal,
        Some(job_id),
        approves_commentary_id,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::commands::{create_note, update_note};
    use crate::config::ModelRef;
    use crate::model::ObjectType;
    use crate::storage::Book;

    fn book() -> (tempfile::TempDir, Book) {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "Test").unwrap();
        (dir, book)
    }

    fn seed(book: &Book, body: &str) -> NoteDto {
        let mut n = create_note(book, ObjectType::Note, "Breaker safety", None).unwrap();
        n.body = body.into();
        update_note(book, n).unwrap()
    }

    fn proposal(note: &NoteDto, task: LlmTask, content: &str) -> Proposal {
        Proposal::new(
            NoteId::parse(&note.id).unwrap(),
            task,
            ModelRef::new(
                crate::llm::selection::LOCAL_PROVIDER,
                crate::onnx::manifest::BUNDLED_LLM_ID,
            ),
            content.to_string(),
            true,
        )
    }

    #[test]
    fn status_reports_local_default_as_not_live_when_model_absent() {
        let (_d, book) = book();
        let status = llm_status(&book);
        assert_eq!(status.provider, crate::llm::selection::LOCAL_PROVIDER);
        assert!(!status.live);
        assert!(status.enabled);
    }

    #[test]
    fn route_status_reports_unavailable_when_local_model_is_missing() {
        let (_d, book) = book();
        let routes = llm_route_statuses(&book);
        let summarize = routes
            .iter()
            .find(|route| route.task == LlmTask::Summarize)
            .unwrap();

        assert_eq!(summarize.provider, crate::llm::selection::LOCAL_PROVIDER);
        assert_eq!(summarize.execution_mode, LlmExecutionMode::Unavailable);
        assert!(!summarize.available);
    }

    #[test]
    fn generate_proposal_errors_when_local_model_is_missing() {
        let (_d, book) = book();
        let note = seed(&book, "Turn the breaker off first.");

        let err = generate_proposal(&book, &note.id, LlmTask::Summarize).unwrap_err();

        assert!(err.to_string().contains("local LLM model"));
    }

    #[test]
    fn route_status_reports_cloud_for_cloud_routed_task() {
        let (_d, mut book) = book();
        book.config.llm.routing.fact_check = ModelRef::new("anthropic", "claude-opus");

        let routes = llm_route_statuses(&book);
        let fact_check = routes
            .iter()
            .find(|route| route.task == LlmTask::FactCheck)
            .unwrap();

        assert_eq!(fact_check.provider, "anthropic");
        assert_eq!(fact_check.model, "claude-opus");
        assert_eq!(fact_check.execution_mode, LlmExecutionMode::Cloud);
        assert!(fact_check.available);
    }

    #[test]
    fn route_status_reports_disabled_when_llm_is_disabled() {
        let (_d, mut book) = book();
        book.config.llm.enabled = false;

        let routes = llm_route_statuses(&book);

        assert!(routes
            .iter()
            .all(|route| route.execution_mode == LlmExecutionMode::Disabled));
        assert!(routes.iter().all(|route| !route.available));
    }

    #[test]
    fn accept_summary_sets_the_summary_field() {
        let (_d, book) = book();
        let note = seed(&book, "Turn the breaker off first. Then test.");
        let proposal = proposal(&note, LlmTask::Summarize, "Turn off the breaker first.");
        let updated = accept_proposal(&book, &proposal, false, false).unwrap();
        assert!(!updated.summary.is_empty());
        assert_eq!(updated.summary, proposal.content);
    }

    #[test]
    fn accept_category_suggest_merges_tags() {
        let (_d, book) = book();
        let note = seed(&book, "breaker breaker electrical panel kitchen breaker");
        let proposal = proposal(&note, LlmTask::CategorySuggest, "breaker, electrical-panel");
        let updated = accept_proposal(&book, &proposal, false, false).unwrap();
        assert!(updated.categories.contains(&"breaker".to_string()));
    }

    #[test]
    fn accept_fact_check_creates_linked_commentary() {
        let (_d, book) = book();
        let note = seed(&book, "Solar pays back in two years guaranteed.");
        let before = book.store.read_all_notes().unwrap().len();
        let proposal = proposal(
            &note,
            LlmTask::FactCheck,
            "The guaranteed two-year payback claim needs support.",
        );
        accept_proposal(&book, &proposal, false, false).unwrap();

        let notes = book.read_all_commentary_notes().unwrap();
        assert_eq!(notes.len(), 1, "a commentary note should be created");
        let commentary = notes
            .iter()
            .find(|n| n.object_type == ObjectType::Commentary)
            .unwrap();
        assert_eq!(book.store.read_all_notes().unwrap().len(), before);
        assert_eq!(
            commentary
                .commentary
                .as_ref()
                .unwrap()
                .parent_note_id
                .to_string(),
            note.id
        );
        assert!(commentary.metadata.authorship.ai_generated);
    }

    #[test]
    fn accept_rewrite_can_archive_the_old_body() {
        let (_d, book) = book();
        let note = seed(&book, "original body kept as history");
        let proposal = proposal(&note, LlmTask::Rewrite, "a cleaner rewritten body");
        let updated = accept_proposal(&book, &proposal, true, false).unwrap();

        assert_eq!(updated.body, "a cleaner rewritten body");
        let archived = book
            .read_all_commentary_notes()
            .unwrap()
            .into_iter()
            .any(|n| n.body.contains("original body kept as history"));
        assert!(
            archived,
            "the previous body should be preserved as a commentary"
        );
    }

    #[test]
    fn unlock_delay_lock_blocks_an_immediate_rewrite_merge() {
        use crate::model::metadata::LockMode;
        let (_d, book) = book();
        let note = seed(&book, "carefully written notes worth protecting");
        crate::app::lifecycle::set_note_lock(&book, &note.id, LockMode::UnlockDelay).unwrap();

        let mut proposal = proposal(&note, LlmTask::Rewrite, "an impulsive late-night rewrite");
        // A freshly-created proposal is inside the delay window → blocked.
        let err = accept_proposal(&book, &proposal, false, false).unwrap_err();
        assert!(matches!(err, CoreError::Locked(_)));
        // The body is untouched.
        assert_eq!(
            book.store.read_note(&proposal.target).unwrap().body,
            "carefully written notes worth protecting"
        );

        // A proposal old enough to clear the delay merges.
        proposal.created_at = Utc::now() - chrono::Duration::hours(48);
        let updated = accept_proposal(&book, &proposal, false, false).unwrap();
        assert_eq!(updated.body, "an impulsive late-night rewrite");
    }

    #[test]
    fn fact_check_gate_lock_requires_a_passing_check_to_rewrite() {
        use crate::model::metadata::LockMode;
        let (_d, book) = book();
        let note = seed(&book, "a claim that must be verified before rewriting");
        crate::app::lifecycle::set_note_lock(&book, &note.id, LockMode::FactCheckGate).unwrap();

        let proposal = proposal(&note, LlmTask::Rewrite, "a revised claim");
        assert!(matches!(
            accept_proposal(&book, &proposal, false, false).unwrap_err(),
            CoreError::Locked(_)
        ));
        // With a passing fact-check it goes through.
        let updated = accept_proposal(&book, &proposal, false, true).unwrap();
        assert_eq!(updated.body, "a revised claim");
    }

    #[test]
    fn locked_note_still_accepts_a_non_body_summary() {
        use crate::model::metadata::LockMode;
        let (_d, book) = book();
        let note = seed(&book, "Turn the breaker off first. Then test.");
        crate::app::lifecycle::set_note_lock(&book, &note.id, LockMode::UnlockDelay).unwrap();
        // Summaries never touch the protected body, so the lock does not block them.
        let proposal = proposal(&note, LlmTask::Summarize, "Turn off the breaker first.");
        assert!(accept_proposal(&book, &proposal, false, false).is_ok());
    }

    #[test]
    fn queued_job_request_serializes_task_options() {
        let request = QueuedLlmJobRequest {
            target_note_id: "note-1".into(),
            task: LlmTask::Rewrite,
            model_override: Some(ModelRef::new("local", "gemma")),
            style_card_id: Some("style-1".into()),
            style_overrides: Some("Use short paragraphs.".into()),
            summary_variant: crate::llm::prompts::SummaryVariant::Mnemonic,
            rewrite_mode: crate::llm::prompts::RewriteMode::Simplify,
            store_result_as_commentary: true,
            for_proposal_id: None,
        };

        let json = serde_json::to_value(&request).unwrap();

        assert_eq!(json["task"], "rewrite");
        assert_eq!(json["style_card_id"], "style-1");
        assert_eq!(json["summary_variant"], "mnemonic");
        assert_eq!(json["rewrite_mode"], "simplify");
        assert!(json["store_result_as_commentary"].as_bool().unwrap());
    }

    #[test]
    fn accept_generate_from_summary_replaces_body() {
        let (_d, book) = book();
        let mut note = seed(&book, "");
        note.summary = "Turn off the breaker before touching the panel.".into();
        let note = update_note(&book, note).unwrap();
        let proposal = proposal(
            &note,
            LlmTask::GenerateFromSummary,
            "Turn off the breaker before touching the electrical panel.",
        );

        let updated = accept_proposal(&book, &proposal, false, false).unwrap();

        assert_eq!(
            updated.body,
            "Turn off the breaker before touching the electrical panel."
        );
        assert!(updated.metadata.authorship.ai_generated);
    }

    #[test]
    fn completed_job_can_be_persisted_as_linked_commentary() {
        let (_d, book) = book();
        let note = seed(&book, "Breaker notes.");
        let proposal = proposal(&note, LlmTask::Summarize, "Turn off the breaker first.");
        let options = LlmTaskOptions {
            store_result_as_commentary: true,
            ..Default::default()
        };

        let commentary =
            create_proposal_commentary(&book, &proposal, "job-123", &options, None).unwrap();

        assert_eq!(commentary.object_type, ObjectType::Commentary);
        assert!(commentary.body.contains("Turn off the breaker first."));
        let meta = commentary.commentary.unwrap();
        assert_eq!(meta.job_id.as_deref(), Some("job-123"));
        assert_eq!(meta.parent_note_id.to_string(), note.id);
        assert!(commentary.metadata.authorship.ai_generated);
    }

    #[test]
    fn prepare_cloud_prompt_uses_routed_provider_model_and_note_text() {
        let (_d, mut book) = book();
        book.config.llm.routing.fact_check = ModelRef::new("anthropic", "claude-opus");
        let note = seed(&book, "Solar pays back in two years guaranteed.");

        let prompt = prepare_cloud_prompt(&book, &note.id, LlmTask::FactCheck, None).unwrap();

        assert_eq!(prompt.provider, "anthropic");
        assert_eq!(prompt.model, "claude-opus");
        assert_eq!(prompt.output_contract, "plain_text_fact_check");
        assert!(prompt.user.contains("Solar pays back"));
        assert!(prompt.system.contains("fact-checker"));
    }

    #[test]
    fn prepare_cloud_prompt_rejects_local_route() {
        let (_d, book) = book();
        let note = seed(&book, "Use the local default.");
        let err = prepare_cloud_prompt(&book, &note.id, LlmTask::Summarize, None).unwrap_err();
        assert!(err.to_string().contains("not a cloud provider"));
    }

    #[test]
    fn prepare_cloud_prompt_accepts_per_action_model_override() {
        let (_d, book) = book();
        let note = seed(&book, "Use a stronger cloud model for this one check.");

        let prompt = prepare_cloud_prompt(
            &book,
            &note.id,
            LlmTask::FactCheck,
            Some(ModelRef::new("anthropic", "claude-sonnet")),
        )
        .unwrap();

        assert_eq!(prompt.provider, "anthropic");
        assert_eq!(prompt.model, "claude-sonnet");
        assert_eq!(prompt.task, LlmTask::FactCheck);
    }

    #[test]
    fn cloud_completion_wraps_as_live_provider_labeled_proposal() {
        let (_d, book) = book();
        let note = seed(&book, "Cloud provider returns this answer.");

        let proposal = proposal_from_cloud_completion(
            &book,
            CloudLlmCompletion {
                target_note_id: note.id.clone(),
                task: LlmTask::DevilsAdvocate,
                provider: "openai".into(),
                model: "gpt-4.1".into(),
                content: "A counterpoint.".into(),
                truncated: false,
            },
        )
        .unwrap();

        assert_eq!(proposal.target.to_string(), note.id);
        assert_eq!(proposal.provider, "openai");
        assert_eq!(proposal.model, "gpt-4.1");
        assert_eq!(proposal.content, "A counterpoint.");
        assert!(proposal.live);
    }
}
