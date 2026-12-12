//! Refuses a run whose prompt would carry nothing to work on. Sent anyway, a blank body comes back
//! as an invented summary, an invented body, or an empty proposal, and every one of those would
//! replace a field of the note.

use crate::error::{CoreError, CoreResult};
use crate::llm::LlmTask;
use crate::markdown::dialect::strip_comments;
use crate::model::Note;

/// Summarize, Grammar and Rewrite need body text the model can see (comments are not sent);
/// GenerateFromSummary needs a summary. Other tasks handle an empty note themselves.
pub fn refuse_empty_llm_input(task: LlmTask, note: &Note) -> CoreResult<()> {
    let missing = match task {
        LlmTask::Summarize | LlmTask::Grammar | LlmTask::Rewrite
            if strip_comments(&note.body).trim().is_empty() =>
        {
            Some("this note has no text to work on yet")
        }
        LlmTask::GenerateFromSummary if note.summary.trim().is_empty() => {
            Some("this note has no summary to write from yet")
        }
        _ => None,
    };
    match missing {
        Some(reason) => Err(CoreError::Llm(format!(
            "{reason}, so nothing was sent to the model"
        ))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ObjectType;

    fn note(summary: &str, body: &str) -> Note {
        let mut note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
        note.summary = summary.into();
        note.body = body.into();
        note
    }

    #[test]
    fn body_tasks_refuse_a_body_that_is_blank_once_comments_are_removed() {
        for task in [LlmTask::Summarize, LlmTask::Grammar, LlmTask::Rewrite] {
            assert!(refuse_empty_llm_input(task, &note("s", "  %%aside%% \n")).is_err());
            assert!(refuse_empty_llm_input(task, &note("", "text")).is_ok());
        }
    }

    #[test]
    fn generate_needs_a_summary_and_other_tasks_are_not_checked() {
        assert!(refuse_empty_llm_input(LlmTask::GenerateFromSummary, &note(" ", "body")).is_err());
        assert!(refuse_empty_llm_input(LlmTask::GenerateFromSummary, &note("s", "")).is_ok());
        assert!(refuse_empty_llm_input(LlmTask::FactCheck, &note("", "")).is_ok());
    }
}
