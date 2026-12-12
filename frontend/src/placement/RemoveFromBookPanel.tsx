// "Remove from book…": the two scopes and a preview of which notes leave the book and where the
// notes that stay re-attach. Presentational; the dialog owns the scope, preview and commit.

import { useId, type RefObject } from 'react';
import type { NoteRemovalPreview, RemovalScope } from '../types/placement';
import {
  REMOVAL_REASSURANCE, REMOVAL_SCOPE_DESCRIPTIONS, REMOVAL_SCOPE_LABELS, chapterPathLabel,
} from './placementDialogConfig';
import { placementNoteRefLabel } from './placementPreviewText';
import type { PreviewRequestState } from './usePlacementPreview';

const REMOVAL_SCOPES = Object.keys(REMOVAL_SCOPE_LABELS) as RemovalScope[];

interface RemoveFromBookPanelProps {
  scope: RemovalScope;
  onScopeChange: (scope: RemovalScope) => void;
  previewState: PreviewRequestState<NoteRemovalPreview>;
  /** Attached to the checked scope radio, for focus on entering this mode. */
  firstControlRef?: RefObject<HTMLInputElement | null>;
  disabled?: boolean;
}

export function RemoveFromBookPanel({ scope, onScopeChange, previewState, firstControlRef, disabled }: RemoveFromBookPanelProps) {
  const legendId = useId();
  return (
    <div className="placement-removal">
      <div role="radiogroup" aria-labelledby={legendId} className="placement-removal__scopes">
        <span id={legendId} className="placement-field-label">What leaves the book</span>
        {REMOVAL_SCOPES.map((candidate) => (
          <label key={candidate} className="placement-removal__scope">
            <input
              type="radio"
              ref={scope === candidate ? firstControlRef : undefined}
              name={`${legendId}-scope`}
              value={candidate}
              checked={scope === candidate}
              onChange={() => onScopeChange(candidate)}
              disabled={disabled}
            />
            <span>
              <span className="placement-removal__scope-label">{REMOVAL_SCOPE_LABELS[candidate]}</span>
              <span className="placement-hint">{REMOVAL_SCOPE_DESCRIPTIONS[candidate]}</span>
            </span>
          </label>
        ))}
      </div>
      <p className="placement-notice">{REMOVAL_REASSURANCE}</p>
      <section className="placement-preview" aria-label="Preview">
        <div role="status" aria-live="polite" className="placement-preview__status">
          <RemovalPreviewBody previewState={previewState} />
        </div>
      </section>
    </div>
  );
}

function RemovalPreviewBody({ previewState }: { previewState: PreviewRequestState<NoteRemovalPreview> }) {
  if (previewState.status === 'idle' || previewState.status === 'loading') return <p className="placement-hint">Previewing…</p>;
  if (previewState.status === 'failed') {
    return <p className="placement-error">Could not preview the removal: {previewState.message}</p>;
  }
  const { preview } = previewState;
  if (preview.refusal_reason) return <p className="placement-error">{preview.refusal_reason}</p>;
  return <>
    <p className="placement-preview__heading">Leaving the book ({preview.leaving_book.length})</p>
    <ul className="placement-preview__list" aria-label="Notes leaving the book">
      {preview.leaving_book.map((note) => <li key={note.id}>{placementNoteRefLabel(note)}</li>)}
    </ul>
    {preview.reattached.length > 0 && <>
      <p className="placement-preview__heading">Staying in the book, re-attached</p>
      <ul className="placement-preview__list" aria-label="Notes re-attached">
        {preview.reattached.map((reattachment) => {
          const chapter = chapterPathLabel(reattachment.chapter_path);
          const after = reattachment.now_after ? `after ${placementNoteRefLabel(reattachment.now_after)}` : 'at the start of the book';
          return (
            <li key={reattachment.note.id}>
              {placementNoteRefLabel(reattachment.note)} — now {after}{chapter ? ` (${chapter})` : ''}
            </li>
          );
        })}
      </ul>
    </>}
    {preview.hidden_reattached_note_count > 0 && (
      <p className="placement-hint">
        {preview.hidden_reattached_note_count === 1
          ? '1 note Book View does not show is re-attached too.'
          : `${preview.hidden_reattached_note_count} notes Book View does not show are re-attached too.`}
      </p>
    )}
  </>;
}
