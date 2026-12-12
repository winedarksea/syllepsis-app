// Settings → AI prompts: the book's per-task system prompts. The user owns the whole prompt
// (stored in `_config.yaml` under `llm.prompt_overrides`); "Restore default" removes the override
// and is the safety net for an edit that breaks a tool's output format.

import { useCallback, useEffect, useState } from 'react';
import { api } from '../../lib/api';
import type { LlmConfig, LlmTask } from '../../types';
import type { SaveConfigSection } from './useBookConfig';
import './LlmPromptsPanel.css';

/** Display order and label for every task the backend lists defaults for. */
const LLM_PROMPT_TASK_LABELS: Record<LlmTask, string> = {
  summarize: 'Summarize',
  fact_check: 'Fact-check',
  devils_advocate: "Devil's advocate",
  grammar: 'Fix grammar',
  category_suggest: 'Suggest categories',
  rewrite: 'Rewrite body',
  generate_from_summary: 'Generate from summary',
  import_split: 'Split imported text',
  unify: 'Draft a merge (unify)',
};

const PROMPT_TEXTAREA_ROWS = 6;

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
    <div className="sv-subpanel llm-prompts">
      <p className="sv-hint llm-prompts-warning" role="note">
        Some tools read the model’s reply in a fixed format: fact-check expects an
        “assessment:” line followed by “notes:”, category suggestions a comma-separated list, and
        import splitting a JSON array. Keep those output instructions when you edit a prompt, or
        the tool may fail. The note itself arrives in tags such as &lt;note_body&gt; and
        &lt;text_to_revise&gt;. Restore default undoes any edit.
      </p>
      {(Object.keys(LLM_PROMPT_TASK_LABELS) as LlmTask[]).map((task) => {
        const defaultPrompt = defaultPrompts[task];
        if (defaultPrompt === undefined) return null;
        return (
          <LlmPromptEditor
            key={task}
            task={task}
            defaultPrompt={defaultPrompt}
            storedOverride={storedOverrides[task]}
            disabled={savingTask !== null}
            saving={savingTask === task}
            onSave={savePromptOverride}
          />
        );
      })}
    </div>
  );
}

function LlmPromptEditor({ task, defaultPrompt, storedOverride, disabled, saving, onSave }: {
  task: LlmTask;
  defaultPrompt: string;
  storedOverride: string | undefined;
  disabled: boolean;
  saving: boolean;
  onSave: (task: LlmTask, overrideText: string | null) => Promise<void>;
}) {
  const modified = hasEffectiveOverride(storedOverride);
  const shownPrompt = modified ? storedOverride : defaultPrompt;
  const [draft, setDraft] = useState(shownPrompt);
  // A save or a reload from the file replaces the draft with what is now stored.
  useEffect(() => { setDraft(shownPrompt); }, [shownPrompt]);

  const label = LLM_PROMPT_TASK_LABELS[task];
  const dirty = draft !== shownPrompt;
  // Saving the default text or a blank box stores nothing, so the book keeps following the default.
  const draftIsDefault = draft.trim() === '' || draft === defaultPrompt;

  const restoreDefault = () => {
    if (storedOverride !== undefined) void onSave(task, null);
    else setDraft(defaultPrompt);
  };

  return (
    <div className="llm-prompt-editor">
      <div className="llm-prompt-header">
        <span className="llm-prompt-label">{label}</span>
        {modified && <span className="llm-prompt-modified">Modified</span>}
      </div>
      <textarea
        className="sv-input llm-prompt-textarea"
        aria-label={`${label} prompt`}
        rows={PROMPT_TEXTAREA_ROWS}
        value={draft}
        onChange={(event) => setDraft(event.target.value)}
      />
      <div className="llm-prompt-actions">
        <button
          type="button"
          className="btn"
          disabled={disabled || (storedOverride === undefined && !dirty)}
          onClick={restoreDefault}
        >
          Restore default
        </button>
        <button
          type="button"
          className="btn btn--primary"
          disabled={disabled || !dirty}
          onClick={() => { void onSave(task, draftIsDefault ? null : draft); }}
        >
          {saving ? 'Saving…' : 'Save'}
        </button>
      </div>
    </div>
  );
}
