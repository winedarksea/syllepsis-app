//! [`LlmService`]: routes a task to its model, builds the prompt, calls the provider, and wraps
//! the reply as a [`Proposal`]. This is the one object the app layer drives for LLM features; it
//! owns the provider seam and the routing config so callers never touch either directly.

use crate::config::{LlmRouting, ModelRef};
use crate::error::{CoreError, CoreResult};
use crate::llm::prompts::{self, LlmTaskOptions};
use crate::llm::proposal::Proposal;
use crate::llm::provider::{LlmProvider, LlmRequest};
use crate::llm::task::LlmTask;
use crate::model::Note;

pub struct LlmService {
    provider: Box<dyn LlmProvider>,
    routing: LlmRouting,
}

impl LlmService {
    pub fn new(provider: Box<dyn LlmProvider>, routing: LlmRouting) -> LlmService {
        LlmService { provider, routing }
    }

    /// Name of the active provider (e.g. `local`).
    pub fn provider_name(&self) -> &str {
        self.provider.name()
    }

    /// Whether the active provider performs real inference.
    pub fn is_live(&self) -> bool {
        self.provider.is_live()
    }

    /// Run `task` over `note` and return the resulting proposal. `known_categories` is only used
    /// by [`LlmTask::CategorySuggest`].
    pub fn generate(
        &self,
        task: LlmTask,
        note: &Note,
        known_categories: &[String],
    ) -> CoreResult<Proposal> {
        self.generate_with_model_ref(
            task,
            task.model_ref(&self.routing).clone(),
            note,
            known_categories,
        )
    }

    /// Run `task` with a caller-selected provider/model instead of the configured route. This is
    /// the per-action override path for "use a stronger model once" without mutating book config.
    pub fn generate_with_model_ref(
        &self,
        task: LlmTask,
        model_ref: ModelRef,
        note: &Note,
        known_categories: &[String],
    ) -> CoreResult<Proposal> {
        self.generate_with_model_ref_and_options(
            task,
            model_ref,
            note,
            known_categories,
            &LlmTaskOptions::default(),
            None,
        )
    }

    /// `system_prompt_override` is the book's override for `task`, passed per call (not held
    /// here) so editing a prompt never forces the long-lived local decoder to reload.
    pub fn generate_with_options(
        &self,
        task: LlmTask,
        note: &Note,
        known_categories: &[String],
        options: &LlmTaskOptions,
        system_prompt_override: Option<&str>,
    ) -> CoreResult<Proposal> {
        self.generate_with_model_ref_and_options(
            task,
            task.model_ref(&self.routing).clone(),
            note,
            known_categories,
            options,
            system_prompt_override,
        )
    }

    pub fn generate_with_model_ref_and_options(
        &self,
        task: LlmTask,
        model_ref: ModelRef,
        note: &Note,
        known_categories: &[String],
        options: &LlmTaskOptions,
        system_prompt_override: Option<&str>,
    ) -> CoreResult<Proposal> {
        if !self.provider.is_live() {
            return Err(CoreError::Llm(format!(
                "provider {} is not a model-backed LLM",
                self.provider.name()
            )));
        }
        let (system, user) = prompts::build_with_options(
            task,
            note,
            known_categories,
            options,
            system_prompt_override,
        );
        if self.provider.name() != model_ref.provider {
            return Err(CoreError::Llm(format!(
                "task {} targets provider {}, but active provider is {}",
                task.as_str(),
                model_ref.provider,
                self.provider.name()
            )));
        }
        let request = LlmRequest {
            task,
            model_ref: model_ref.clone(),
            system,
            user,
            cancellation: options.cancellation.clone(),
        };
        tracing::info!(
            task = task.as_str(),
            provider = self.provider.name(),
            model = %model_ref.model,
            live = self.provider.is_live(),
            note = %crate::log_redaction::loggable(&note.id),
            "llm: generating proposal"
        );
        let started = std::time::Instant::now();
        let response = self.provider.complete(&request)?;
        tracing::info!(
            task = task.as_str(),
            provider = self.provider.name(),
            elapsed_ms = started.elapsed().as_millis(),
            chars = response.text.len(),
            "llm: proposal ready"
        );

        let mut proposal = Proposal::new(note.id.clone(), task, model_ref, response.text, true);
        proposal.truncated = response.truncated;
        Ok(proposal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ModelRef;
    use crate::llm::provider::LlmResponse;
    use crate::model::ObjectType;

    fn service() -> LlmService {
        LlmService::new(Box::new(LiveProvider), LlmRouting::default())
    }

    struct LiveProvider;
    impl LlmProvider for LiveProvider {
        fn name(&self) -> &str {
            "local"
        }

        fn complete(&self, request: &LlmRequest) -> CoreResult<LlmResponse> {
            Ok(LlmResponse {
                text: format!("{}:ok", request.model_ref.model),
                truncated: false,
            })
        }
    }

    fn note(body: &str) -> Note {
        let mut n = Note::new(ObjectType::Note, "Breaker safety", "syllepsis_001");
        n.body = body.into();
        n
    }

    #[test]
    fn generate_summarize_produces_pending_proposal() {
        let svc = service();
        let n = note("Always switch off the breaker first. Then test the wire.");
        let p = svc.generate(LlmTask::Summarize, &n, &[]).unwrap();
        assert_eq!(p.task, LlmTask::Summarize);
        assert_eq!(p.target, n.id);
        assert!(p.live);
        assert!(!p.content.is_empty());
    }

    #[test]
    fn proposal_records_provider_and_model_ref() {
        let svc = service();
        let n = note("Always switch off the breaker first.");
        let proposal = svc.generate(LlmTask::Summarize, &n, &[]).unwrap();
        assert_eq!(proposal.provider, "local");
        assert_eq!(proposal.model, crate::onnx::manifest::BUNDLED_LLM_ID);
        assert!(proposal.live);
    }

    #[test]
    fn live_provider_rejects_mismatched_route_provider() {
        struct LiveProvider;
        impl LlmProvider for LiveProvider {
            fn name(&self) -> &str {
                "local"
            }

            fn complete(&self, _request: &LlmRequest) -> CoreResult<LlmResponse> {
                Ok(LlmResponse {
                    text: "ok".into(),
                    truncated: false,
                })
            }
        }

        let routing = LlmRouting {
            summarize: ModelRef::new("anthropic", "claude-opus"),
            ..Default::default()
        };
        let svc = LlmService::new(Box::new(LiveProvider), routing);
        let err = svc
            .generate(LlmTask::Summarize, &note("body"), &[])
            .unwrap_err();
        assert!(err.to_string().contains("targets provider anthropic"));
    }

    #[test]
    fn provider_stopping_at_the_token_limit_marks_the_proposal_truncated() {
        struct TokenLimitProvider;
        impl LlmProvider for TokenLimitProvider {
            fn name(&self) -> &str {
                "local"
            }

            fn complete(&self, _request: &LlmRequest) -> CoreResult<LlmResponse> {
                Ok(LlmResponse {
                    text: "The breaker must be".into(),
                    truncated: true,
                })
            }
        }

        let svc = LlmService::new(Box::new(TokenLimitProvider), LlmRouting::default());
        let proposal = svc.generate(LlmTask::Rewrite, &note("body"), &[]).unwrap();
        assert!(proposal.truncated);
    }

    #[test]
    fn the_task_options_cancellation_flag_reaches_the_provider() {
        struct CancellableProvider;
        impl LlmProvider for CancellableProvider {
            fn name(&self) -> &str {
                "local"
            }

            fn complete(&self, request: &LlmRequest) -> CoreResult<LlmResponse> {
                request.cancellation.check()?;
                Ok(LlmResponse {
                    text: "done".into(),
                    truncated: false,
                })
            }
        }
        let svc = LlmService::new(Box::new(CancellableProvider), LlmRouting::default());
        let options = LlmTaskOptions::default();
        options.cancellation.cancel();

        let error = svc
            .generate_with_options(LlmTask::Rewrite, &note("body"), &[], &options, None)
            .unwrap_err();

        assert!(error
            .to_string()
            .contains(crate::llm::LLM_GENERATION_CANCELLED_MESSAGE));
    }

    #[test]
    fn live_provider_allows_matching_per_action_override() {
        let svc = LlmService::new(Box::new(LiveProvider), LlmRouting::default());
        let proposal = svc
            .generate_with_model_ref(
                LlmTask::Summarize,
                ModelRef::new("local", "larger-local-model"),
                &note("body"),
                &[],
            )
            .unwrap();

        assert_eq!(proposal.provider, "local");
        assert_eq!(proposal.model, "larger-local-model");
        assert_eq!(proposal.content, "larger-local-model:ok");
        assert!(proposal.live);
    }
}
