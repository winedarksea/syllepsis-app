// Settings → AI prompts: the book's per-task system prompts. The user owns the whole prompt
// (stored in `_config.yaml` under `llm.prompt_overrides`). Saving the built-in text removes the
// override, which is the safety net for an edit that breaks a tool's output format.

import { useCallback, useEffect, useState } from 'react';
import { api } from '../../lib/api';
import type { LlmConfig, LlmTask } from '../../types';
import type { SaveConfigSection } from './useBookConfig';
import { LlmPromptEditor, type LlmPromptTaskDescription } from './LlmPromptEditor';
import './LlmPromptsPanel.css';

/** Display order, label and per-tool notes for every task the backend lists defaults for. */
const LLM_PROMPT_TASK_DESCRIPTIONS: Record<LlmTask, LlmPromptTaskDescription> = {
  summarize: { label: 'Summarize', purpose: 'Writes the short summary shown under a note’s title.' },
  fact_check: {
    label: 'Fact-check',
    purpose: 'Rates the note’s claims and explains any problems.',
    requiredReplyFormat: 'Keep the reply format: an “assessment:” line followed by “notes:”. Fact-check reads both.',
  },
  devils_advocate: { label: 'Devil’s advocate', purpose: 'Argues against the note’s main position.' },
  grammar: { label: 'Fix grammar', purpose: 'Fixes spelling, grammar and punctuation in the body.' },
  category_suggest: {
    label: 'Suggest categories',
    purpose: 'Proposes categories for the note.',
    requiredReplyFormat: 'Keep the reply format: tags on one line, separated by commas.',
  },
  rewrite: { label: 'Rewrite body', purpose: 'Rewrites the body in the chosen style.' },
  generate_from_summary: { label: 'Generate from summary', purpose: 'Drafts a body from the note’s summary.' },
  import_split: {
    label: 'Split imported text',
    purpose: 'Splits pasted or imported text into separate notes.',
    requiredReplyFormat: 'Keep the reply format: a JSON array of notes with title, body and categories.',
  },
  unify: { label: 'Draft a merge (unify)', purpose: 'Merges several notes into one draft.' },
};

// Optional on the wire: an empty map is never written to `_config.yaml`.
type LlmPromptOverrides = NonNullable<LlmConfig['prompt_overrides']>;
type DefaultPrompts = Partial<Record<LlmTask, string>>;

/** A stored override counts only when non-blank: the backend sends the default for a blank one. */
function hasEffectiveOverride(override: string | undefined): override is string {
  return override !== undefined && override.trim() !== '';
}

export function LlmPromptsPanel({ llm, saveConfig, onSaved, onError }: {
  llm: LlmConfig;
  saveConfig: SaveConfigSection;
  onSaved: (message: string) => void;
  /** Receives the raw rejection (a `StaleConfigError` or a message). */
  onError: (error: unknown) => void;
}) {
  const [defaultPrompts, setDefaultPrompts] = useState<DefaultPrompts | null>(null);
  const [savingTask, setSavingTask] = useState<LlmTask | null>(null);
  const storedOverrides: LlmPromptOverrides = llm.prompt_overrides ?? {};

  useEffect(() => {
    let cancelled = false;
    api.llmDefaultPrompts()
      .then((prompts) => { if (!cancelled) setDefaultPrompts(prompts); })
      .catch((e) => { if (!cancelled) onError(e); });
    return () => { cancelled = true; };
  }, [onError]);

  // `null` removes the task's key, so the book follows the built-in default again.
  const savePromptOverride = useCallback(async (task: LlmTask, overrideText: string | null) => {
    const nextOverrides: LlmPromptOverrides = { ...llm.prompt_overrides };
    if (overrideText === null) delete nextOverrides[task];
    else nextOverrides[task] = overrideText;
    // Spread the saved section: the other `llm` fields belong to the AI defaults panel.
    const next: LlmConfig = { ...llm, prompt_overrides: nextOverrides };
    setSavingTask(task);
    try {
      await saveConfig('llm', next, (expected) => api.updateLlmConfig(next, expected));
      onSaved(overrideText === null ? 'AI prompt restored to default.' : 'AI prompt saved.');
    } catch (e) {
      onError(e);
    } finally {
      setSavingTask(null);
    }
  }, [llm, saveConfig, onSaved, onError]);

  if (!defaultPrompts) return <p className="sv-hint">Loading prompts…</p>;

  return (
    <div className="llm-prompts">
      <p className="sv-hint llm-prompts-intro">
        Each AI tool sends the model one of these instructions. Edits apply to this book only. The
        note reaches the model inside tags such as &lt;note_body&gt; and &lt;text_to_revise&gt;, so
        refer to it by those names.
      </p>
      <div className="llm-prompt-list">
        {(Object.keys(LLM_PROMPT_TASK_DESCRIPTIONS) as LlmTask[]).map((task) => {
          const defaultPrompt = defaultPrompts[task];
          if (defaultPrompt === undefined) return null;
          const storedOverride = storedOverrides[task];
          return (
            <LlmPromptEditor
              key={task}
              task={task}
              description={LLM_PROMPT_TASK_DESCRIPTIONS[task]}
              defaultPrompt={defaultPrompt}
              storedOverride={hasEffectiveOverride(storedOverride) ? storedOverride : undefined}
              disabled={savingTask !== null}
              saving={savingTask === task}
              onSave={savePromptOverride}
            />
          );
        })}
      </div>
    </div>
  );
}
