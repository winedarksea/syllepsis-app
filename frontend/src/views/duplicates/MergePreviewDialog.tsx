// Editable merge preview: core proposes the merged title, summary and body (`prepare_merge`), the
// user edits them, and Commit writes them (`commit_merge`), trashing the sources. The edited text
// is never discarded by the dialog: a refused commit keeps it, and a conflict (a participant
// changed after the preview) re-prepares the draft around it and shows what changed. Closing with
// edits asks first.

import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { Icon } from '../../components/Icon';
import { useModalDialog } from '../../components/useModalDialog';
import { api } from '../../lib/api';
import { requestConfirmation } from '../../lib/confirmDialogStore';
import { mergeNoteLabel } from '../../editor/mergeCandidateRanking';
import type { MergeDraft, MergeNotesRequest, MergeNotesResult, NoteDto } from '../../types';
import {
  editableFieldsOf,
  hasEditsBeyondDraft,
  isMergeConflictError,
  MERGE_EDITABLE_FIELDS,
  reconcileEditsWithFreshDraft,
  type MergeConflictNotice,
  type MergeEditableField,
  type MergeEditableFields,
} from './mergeDraftReconcile';
import { pendingMergePreviewFor, useMergePreviewDraftStore } from './mergePreviewDraftStore';
import {
  MergeConflictSection,
  MergePrivacySection,
  MergeRepointsSection,
  MergeTrashedSourcesSection,
} from './MergePreviewSections';
import './MergePreviewDialog.css';

const MERGED_BODY_EDITOR_ROWS = 14;
const DISCARD_MERGE_EDITS_MESSAGE = 'Discard your edits to the merged text?';
/** Core's refusal when the request no longer matches what the draft was made from. */
const PREPARE_AGAIN_ERROR_PATTERN = /prepare the merge again/i;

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

function pinLockedParticipantIds(request: MergeNotesRequest, notesById: ReadonlyMap<string, NoteDto>): string[] {
  return [request.target_note_id, ...request.source_note_ids].filter((noteId) => notesById.get(noteId)?.pin_locked === true);
}

export function MergePreviewDialog({
  request: requestAtMount,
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
  // An unfinished preview of the same merge (the dialog was unmounted by navigation) resumes
  // with the user's edits instead of a fresh proposal.
  // Fixed for the dialog's lifetime: the parent remounts it for another merge.
  const [request] = useState(requestAtMount);
  const [restoredPending] = useState(() => pendingMergePreviewFor(
    requestAtMount,
    pinLockedParticipantIds(requestAtMount, new Map(notes.map((note) => [note.id, note]))),
  ));
  const [phase, setPhase] = useState<PreviewPhase>(restoredPending ? 'editing' : 'loading');
  const [draft, setDraft] = useState<MergeDraft | null>(restoredPending?.draft ?? null);
  const [edited, setEdited] = useState<MergeEditableFields | null>(restoredPending?.edited ?? null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [canReprepare, setCanReprepare] = useState(false);
  const [conflictNotice, setConflictNotice] = useState<MergeConflictNotice | null>(restoredPending?.conflictNotice ?? null);
  const [unconfirmedFields, setUnconfirmedFields] = useState<MergeEditableField[]>(restoredPending?.unconfirmedConflictFields ?? []);
  const [followThroughWarnings, setFollowThroughWarnings] = useState<string[]>([]);
  const savePendingMergePreview = useMergePreviewDraftStore((state) => state.savePendingMergePreview);
  const clearPendingMergePreview = useMergePreviewDraftStore((state) => state.clearPendingMergePreview);
  const dialogRef = useRef<HTMLDivElement>(null);
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);

  const notesById = useMemo(() => new Map(notes.map((note) => [note.id, note])), [notes]);
  const pinLockedNoteIds = useMemo(() => pinLockedParticipantIds(request, notesById), [notesById, request]);
  const clearPendingMergePreviewsInvolvingNotes = useMergePreviewDraftStore(
    (state) => state.clearPendingMergePreviewsInvolvingNotes,
  );
  // A participant locked since its draft was saved (sync, pack import): drop the stored text.
  useEffect(() => {
    clearPendingMergePreviewsInvolvingNotes(pinLockedNoteIds);
  }, [clearPendingMergePreviewsInvolvingNotes, pinLockedNoteIds]);
  const noteLabel = useCallback((noteId: string) => {
    const note = notesById.get(noteId);
    return note ? mergeNoteLabel(note) : noteId;
  }, [notesById]);

  const showError = (message: string, offerReprepare: boolean) => {
    setErrorMessage(message);
    setCanReprepare(offerReprepare);
  };

  const prepareInitialDraft = useCallback(async () => {
    setPhase('loading');
    try {
      const prepared = await api.prepareMerge(request);
      if (!mountedRef.current) return;
      setDraft(prepared);
      setEdited(editableFieldsOf(prepared));
      setErrorMessage(null);
      setCanReprepare(false);
    } catch (prepareError) {
      if (!mountedRef.current) return;
      setErrorMessage(String(prepareError));
      setCanReprepare(true);
    }
    if (mountedRef.current) setPhase('editing');
  }, [request]);

  useEffect(() => {
    if (!restoredPending) void prepareInitialDraft();
  }, [prepareInitialDraft, restoredPending]);

  // Mirror an edited preview into the store so navigation away cannot lose it.
  useEffect(() => {
    if (phase !== 'editing' && phase !== 'committing') return;
    if (!draft || !edited) return;
    if (hasEditsBeyondDraft(draft, edited) || unconfirmedFields.length > 0) {
      savePendingMergePreview({
        request, draft, edited, conflictNotice, unconfirmedConflictFields: unconfirmedFields, pinLockedNoteIds,
      });
    } else {
      clearPendingMergePreview(request.target_note_id);
    }
  }, [clearPendingMergePreview, conflictNotice, draft, edited, phase, pinLockedNoteIds, request, savePendingMergePreview, unconfirmedFields]);

  const updateField = (field: MergeEditableField, value: string) => {
    setEdited((current) => (current ? { ...current, [field]: value } : current));
  };

  /** Re-read the draft around the user's edits. Fields they edited and whose proposal changed
   * must be confirmed with "Keep mine" before the next commit. */
  const refreshAroundEdits = async (currentDraft: MergeDraft, currentEdits: MergeEditableFields, failureContext: string) => {
    try {
      const freshDraft = await api.prepareMerge(request);
      if (!mountedRef.current) return;
      const { fields, notice } = reconcileEditsWithFreshDraft(currentDraft, freshDraft, currentEdits);
      setDraft(freshDraft);
      setEdited(fields);
      setConflictNotice(notice);
      setUnconfirmedFields(MERGE_EDITABLE_FIELDS.filter((field) => notice.freshValuesBesideEdits[field] !== undefined));
      setErrorMessage(null);
      setCanReprepare(false);
    } catch (prepareError) {
      if (!mountedRef.current) return;
      // Keep the old draft and the edits: committing again re-checks and fails safely.
      showError(`${failureContext}\nThe preview could not be refreshed: ${String(prepareError)}`, true);
    }
  };

  const reprepare = async () => {
    if (!draft || !edited) {
      await prepareInitialDraft();
      return;
    }
    setPhase('loading');
    await refreshAroundEdits(draft, edited, errorMessage ?? 'Re-preparing the merge failed.');
    if (mountedRef.current) setPhase('editing');
  };

  const commit = async () => {
    if (!draft || !edited || unconfirmedFields.length > 0) return;
    setPhase('committing');
    setErrorMessage(null);
    setCanReprepare(false);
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
      clearPendingMergePreview(request.target_note_id);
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
      setUnconfirmedFields([]);
      if (isMergeConflictError(message)) await refreshAroundEdits(draft, edited, message);
      else showError(message, PREPARE_AGAIN_ERROR_PATTERN.test(message));
      if (mountedRef.current) setPhase('editing');
    }
  };

  const busy = phase === 'loading' || phase === 'committing';
  // Closing is refused only mid-commit (its result must be shown); a late prepare result after a
  // close is ignored.
  const requestClose = useCallback(async () => {
    if (phase === 'committing') return;
    const hasEdits = phase === 'editing' && draft && edited && hasEditsBeyondDraft(draft, edited);
    if (hasEdits) {
      const confirmed = await requestConfirmation({ message: DISCARD_MERGE_EDITS_MESSAGE, confirmLabel: 'Discard', destructive: true });
      if (!confirmed) return;
    }
    clearPendingMergePreview(request.target_note_id);
    onClose();
  }, [clearPendingMergePreview, draft, edited, onClose, phase, request.target_note_id]);
  useModalDialog(dialogRef, requestClose);

  return createPortal(
    // No backdrop-click close: a stray click must not throw away an edited merge.
    <div className="editor-dialog-backdrop" role="presentation">
      <div
        ref={dialogRef}
        className="editor-dialog merge-preview-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Merge preview"
        tabIndex={-1}
      >
        <div className="editor-dialog-header">
          <h3>{phase === 'committed_with_warnings' ? 'Merged, with warnings' : 'Review merge'}</h3>
          <button onClick={requestClose} aria-label="Close" disabled={phase === 'committing'}><Icon name="close" size={16} /></button>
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
              {restoredPending && !conflictNotice && (
                <p className="merge-preview-muted" role="status">Restored your unfinished merge edits.</p>
              )}
              {conflictNotice && (
                <MergeConflictSection
                  notice={conflictNotice}
                  noteLabel={noteLabel}
                  unconfirmedFields={unconfirmedFields}
                  onKeepMine={(field) => setUnconfirmedFields((current) => current.filter((pending) => pending !== field))}
                />
              )}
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
          {unconfirmedFields.length > 0 && (
            <p className="merge-preview-muted">Choose “Keep my …” for each changed field above before committing.</p>
          )}
        </div>
        <div className="editor-dialog-actions">
          {phase === 'committed_with_warnings' ? (
            <button className="picker-btn picker-btn-primary" onClick={onClose}>Close</button>
          ) : (
            <>
              <button className="picker-btn picker-btn-secondary" onClick={requestClose} disabled={phase === 'committing'}>Cancel</button>
              {canReprepare && (
                <button className="picker-btn picker-btn-secondary" onClick={() => void reprepare()} disabled={busy}>
                  Re-prepare
                </button>
              )}
              <button
                className="picker-btn picker-btn-primary"
                disabled={busy || !draft || !edited || unconfirmedFields.length > 0}
                onClick={() => void commit()}
              >
                {phase === 'committing' ? 'Merging…' : 'Commit merge'}
              </button>
            </>
          )}
        </div>
      </div>
    </div>,
    document.body,
  );
}
