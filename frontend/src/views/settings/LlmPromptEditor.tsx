// One collapsible card in Settings → AI prompts. Buttons appear only when they would do something:
// Save/Discard while the box differs from what is stored, Restore default while it differs from
// the built-in text. Restore default only fills the box; the user still saves, so a custom prompt
// is never thrown away by a single tap.

import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { LlmTask } from '../../types';
import { Icon } from '../../components/Icon';

export interface LlmPromptTaskDescription {
  label: string;
  /** What the tool does, shown under the label so a collapsed card is still self-explanatory. */
  purpose: string;
  /** The reply shape the app parses. Present only for tools that fail on a free-form reply. */
  requiredReplyFormat?: string;
}

export function LlmPromptEditor({ task, description, defaultPrompt, storedOverride, disabled, saving, onSave }: {
  task: LlmTask;
  description: LlmPromptTaskDescription;
  defaultPrompt: string;
  /** A non-blank stored override; blank ones are passed as `undefined` (the backend ignores them). */
  storedOverride: string | undefined;
  disabled: boolean;
  saving: boolean;
  onSave: (task: LlmTask, overrideText: string | null) => Promise<void>;
}) {
  const modified = storedOverride !== undefined;
  const shownPrompt = storedOverride ?? defaultPrompt;
  const [draft, setDraft] = useState(shownPrompt);
  const [open, setOpen] = useState(false);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  // A save or a reload from the file replaces the draft with what is now stored.
  useEffect(() => { setDraft(shownPrompt); }, [shownPrompt]);

  // Grow the box to fit the prompt so the page scrolls, not a small box inside it (awkward on
  // touch). A closed <details> has no layout, so measure again when it opens.
  useLayoutEffect(() => {
    const textarea = textareaRef.current;
    if (!open || !textarea) return;
    textarea.style.height = 'auto';
    // scrollHeight leaves out the border, which a border-box height includes.
    const borderHeight = textarea.offsetHeight - textarea.clientHeight;
    textarea.style.height = `${textarea.scrollHeight + borderHeight}px`;
  }, [draft, open]);

  const dirty = draft !== shownPrompt;
  const differsFromDefault = draft !== defaultPrompt;
  // Saving the default text or a blank box stores nothing, so the book keeps following the default.
  const draftIsDefault = draft.trim() === '' || !differsFromDefault;
  const promptId = `llm-prompt-${task}`;

  return (
    <details className="llm-prompt-card" onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary className="llm-prompt-summary">
        <span className="llm-prompt-heading">
          <span className="llm-prompt-label">{description.label}</span>
          <span className="llm-prompt-purpose">{description.purpose}</span>
        </span>
        {dirty
          ? <span className="sv-badge llm-prompt-badge--unsaved">Unsaved</span>
          : modified && <span className="sv-badge ok">Modified</span>}
        <Icon name="expand_more" size={20} className="llm-prompt-chevron" />
      </summary>
      <div className="llm-prompt-body">
        {description.requiredReplyFormat && (
          <p className="llm-prompt-format" role="note">
            <Icon name="info" size={16} className="llm-prompt-format-icon" />
            <span>{description.requiredReplyFormat}</span>
          </p>
        )}
        <textarea
          ref={textareaRef}
          id={promptId}
          className="llm-prompt-textarea"
          aria-label={`${description.label} prompt`}
          rows={6}
          spellCheck
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
        />
        {(dirty || differsFromDefault) && (
          <div className="llm-prompt-actions">
            {differsFromDefault && (
              <button
                type="button"
                className="btn btn--ghost btn--sm llm-prompt-restore"
                disabled={disabled}
                onClick={() => setDraft(defaultPrompt)}
              >
                <Icon name="restart_alt" size={16} />
                Restore default
              </button>
            )}
            {dirty && (
              <>
                <button type="button" className="btn btn--sm" disabled={disabled} onClick={() => setDraft(shownPrompt)}>
                  Discard
                </button>
                <button
                  type="button"
                  className="btn btn--primary btn--sm"
                  disabled={disabled}
                  onClick={() => { void onSave(task, draftIsDefault ? null : draft); }}
                >
                  {saving ? 'Saving…' : 'Save'}
                </button>
              </>
            )}
          </div>
        )}
      </div>
    </details>
  );
}
