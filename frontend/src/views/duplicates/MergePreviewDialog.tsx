// Editable merge preview: core proposes the merged title, summary and body (`prepare_merge`), the
// user edits them, and Commit writes them (`commit_merge`), trashing the sources. The edited text
// is never discarded by the dialog: a refused commit keeps it, and a conflict (a participant
// changed after the preview) re-prepares the draft around it and shows what changed. Closing with
// edits asks first.

import { useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import { Icon } from '../../components/Icon';
import { api } from '../../lib/api';
import { mergeNoteLabel } from '../../editor/mergeCandidateRanking';
import type { MergeDraft, MergeNotesRequest, MergeNotesResult, NoteDto } from '../../types';
import {
  editableFieldsOf,
  hasEditsBeyondDraft,
  isMergeConflictError,
  reconcileEditsWithFreshDraft,
  type MergeConflictNotice,
  type MergeEditableFields,
} from './mergeDraftReconcile';
import {
  MergeConflictSection,
  MergePrivacySection,
  MergeRepointsSection,
  MergeTrashedSourcesSection,
} from './MergePreviewSections';
import './MergePreviewDialog.css';

const MERGED_BODY_EDITOR_ROWS = 14;
const DISCARD_MERGE_EDITS_MESSAGE = 'Discard your edits to the merged text?';

/** Handed to `renderBodyActions` (e.g. a "Draft with AI" button) to read and replace the edited
 * body. Replacing goes through the same state as typing, so it is kept across conflicts too. */
export interface MergeBodyControls {
  draft: MergeDraft;
  editedBody: string;
  replaceEditedBody: (body: string) => void;
  /** True while a commit or re-prepare runs; actions should be disabled. */
  busy: boolean;
}

type PreviewPhase = 'loading' | 'editing' | 'committing' | 'committed_with_warnings';

export function MergePreviewDialog({
  request,
  notes,
  onCommitted,
  onClose,
  renderBodyActions,
}: {
  request: MergeNotesRequest;
  /** For labelling participants and re-pointed notes; ids not found are shown as-is. */
  notes: NoteDto[];
  /** Called once the target is written, before any follow-through warnings are shown. */
  onCommitted: (result: MergeNotesResult) => void;
  onClose: () => void;
  /** Slot beside the body editor for actions that fill the body. */
  renderBodyActions?: (controls: MergeBodyControls) => ReactNode;
}) {
  const [phase, setPhase] = useState<PreviewPhase>('loading');
  const [draft, setDraft] = useState<MergeDraft | null>(null);
  const [edited, setEdited] = useState<MergeEditableFields | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [conflictNotice, setConflictNotice] = useState<MergeConflictNotice | null>(null);
  const [followThroughWarnings, setFollowThroughWarnings] = useState<string[]>([]);

  const notesById = useMemo(() => new Map(notes.map((note) => [note.id, note])), [notes]);
  const noteLabel = useCallback((noteId: string) => {
    const note = notesById.get(noteId);
    return note ? mergeNoteLabel(note) : noteId;
  }, [notesById]);

  const { target_note_id: targetNoteId } = request;
  const sourceIdsKey = request.source_note_ids.join('\n');
  useEffect(() => {
    let cancelled = false;
    api.prepareMerge({ target_note_id: targetNoteId, source_note_ids: sourceIdsKey.split('\n') })
      .then((prepared) => {
        if (cancelled) return;
        setDraft(prepared);
        setEdited(editableFieldsOf(prepared));
        setPhase('editing');
      })
      .catch((prepareError) => {
        if (cancelled) return;
        setErrorMessage(String(prepareError));
        setPhase('editing');
      });
    return () => { cancelled = true; };
  }, [targetNoteId, sourceIdsKey]);

  const updateField = (field: keyof MergeEditableFields, value: string) => {
    setEdited((current) => (current ? { ...current, [field]: value } : current));
  };

  const refreshAfterConflict = async (currentDraft: MergeDraft, currentEdits: MergeEditableFields, conflictMessage: string) => {
    try {
      const freshDraft = await api.prepareMerge(request);
      const { fields, notice } = reconcileEditsWithFreshDraft(currentDraft, freshDraft, currentEdits);
      setDraft(freshDraft);
      setEdited(fields);
      setConflictNotice(notice);
    } catch (prepareError) {
      // Keep the old draft and the edits: committing again re-checks and fails safely.
      setErrorMessage(`${conflictMessage}\nThe preview could not be refreshed: ${String(prepareError)}`);
    }
  };

  const commit = async () => {
    if (!draft || !edited) return;
    setPhase('committing');
    setErrorMessage(null);
    try {
      const result = await api.commitMerge({
        target_note_id: draft.target_note_id,
        source_note_ids: draft.source_note_ids,
        title: edited.title,
        summary: edited.summary,
        body: edited.body,
        categories: draft.categories,
        base_content_hashes: draft.base_content_hashes,
      });
      onCommitted(result);
      if (result.follow_through_warnings.length === 0) {
        onClose();
        return;
      }
      setFollowThroughWarnings(result.follow_through_warnings);
      setPhase('committed_with_warnings');
    } catch (commitError) {
      const message = String(commitError);
      setConflictNotice(null);
      if (isMergeConflictError(message)) await refreshAfterConflict(draft, edited, message);
      else setErrorMessage(message);
      setPhase('editing');
    }
  };

  const busy = phase === 'loading' || phase === 'committing';
  const requestClose = () => {
    if (busy) return;
    if (phase === 'editing' && draft && edited && hasEditsBeyondDraft(draft, edited)
      && !window.confirm(DISCARD_MERGE_EDITS_MESSAGE)) return;
    onClose();
  };

  return (
    // No backdrop-click close: a stray click must not throw away an edited merge.
    <div className="editor-dialog-backdrop" role="presentation">
      <div className="editor-dialog merge-preview-dialog" role="dialog" aria-modal="true" aria-label="Merge preview">
        <div className="editor-dialog-header">
          <h3>{phase === 'committed_with_warnings' ? 'Merged, with warnings' : 'Review merge'}</h3>
          <button onClick={requestClose} aria-label="Close" disabled={busy}><Icon name="close" size={16} /></button>
        </div>
        <div className="editor-dialog-body">
          {phase === 'loading' && <p className="merge-preview-muted">Preparing the merge…</p>}
          {phase === 'committed_with_warnings' && (
            <ul className="merge-preview-warnings" role="list" aria-label="Follow-through warnings">
              {followThroughWarnings.map((warning) => <li key={warning}>{warning}</li>)}
            </ul>
          )}
          {(phase === 'editing' || phase === 'committing') && draft && edited && (
            <>
              <div className="editor-dialog-target">
                Into: <strong>{noteLabel(draft.target_note_id)}</strong>
              </div>
              {conflictNotice && <MergeConflictSection notice={conflictNotice} noteLabel={noteLabel} />}
              <label className="merge-preview-field">
                Title
                <input
                  aria-label="Merged title"
                  value={edited.title}
                  onChange={(event) => updateField('title', event.target.value)}
                  disabled={busy}
                />
              </label>
              <label className="merge-preview-field">
                Summary
                <input
                  aria-label="Merged summary"
                  value={edited.summary}
                  onChange={(event) => updateField('summary', event.target.value)}
                  disabled={busy}
                />
              </label>
              <div className="merge-preview-field">
                <div className="merge-preview-body-header">
                  <span>Body</span>
                  {renderBodyActions?.({
                    draft,
                    editedBody: edited.body,
                    replaceEditedBody: (body) => updateField('body', body),
                    busy,
                  })}
                </div>
                <textarea
                  aria-label="Merged body"
                  value={edited.body}
                  rows={MERGED_BODY_EDITOR_ROWS}
                  onChange={(event) => updateField('body', event.target.value)}
                  disabled={busy}
                />
              </div>
              <MergePrivacySection draft={draft} />
              <MergeTrashedSourcesSection draft={draft} noteLabel={noteLabel} />
              <MergeRepointsSection draft={draft} noteLabel={noteLabel} />
            </>
          )}
          {errorMessage && <div className="editor-dialog-error" role="alert">{errorMessage}</div>}
        </div>
        <div className="editor-dialog-actions">
          {phase === 'committed_with_warnings' ? (
            <button className="picker-btn picker-btn-primary" onClick={onClose}>Close</button>
          ) : (
            <>
              <button className="picker-btn picker-btn-secondary" onClick={requestClose} disabled={busy}>Cancel</button>
              <button
                className="picker-btn picker-btn-primary"
                disabled={busy || !draft || !edited}
                onClick={() => void commit()}
              >
                {phase === 'committing' ? 'Merging…' : 'Commit merge'}
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
