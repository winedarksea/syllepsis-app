// Merge into the open note: the source picker, then the editable preview. Unsaved editor text is
// saved before the preview reads the note from disk. An unfinished preview with edits (kept in
// mergePreviewDraftStore when navigation unmounted it) reopens when its target note is opened.

import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { MergeDialog } from './MergeDialog';
import { DraftWithAiButton } from '../views/duplicates/DraftWithAiButton';
import { MergePreviewDialog } from '../views/duplicates/MergePreviewDialog';
import { useMergePreviewDraftStore } from '../views/duplicates/mergePreviewDraftStore';
import { api } from '../lib/api';
import type { MergeNotesRequest, MergeNotesResult, NoteDto } from '../types';

export function useMergeFlow({
  note,
  persistBeforeLeaving,
  unsavedTextBlockedMessage,
  onMerged,
}: {
  note: NoteDto | null;
  /** False when unsaved text could not be saved; the merge must not start then. */
  persistBeforeLeaving: () => Promise<boolean>;
  unsavedTextBlockedMessage: string;
  /** Apply the merged target to the editor. */
  onMerged: (result: MergeNotesResult) => void;
}): { openMergePicker: () => void; mergeDialogs: ReactNode } {
  const [pickerOpen, setPickerOpen] = useState(false);
  const [previewRequest, setPreviewRequest] = useState<MergeNotesRequest | null>(null);
  const noteId = note?.id ?? null;
  const restoreCheckedForNoteIdRef = useRef<string | null>(null);
  // Full notes (the picker searches bodies), read each time a merge dialog opens rather than on
  // every note open; a fresh read also drops sources trashed by the previous merge.
  const [allNotes, setAllNotes] = useState<NoteDto[]>([]);
  const mergeDialogOpen = pickerOpen || previewRequest !== null;
  useEffect(() => {
    if (!mergeDialogOpen) return;
    let cancelled = false;
    api.listNotes()
      .then((notes) => { if (!cancelled) setAllNotes(notes); })
      .catch(() => {});
    return () => { cancelled = true; };
  }, [mergeDialogOpen]);

  useEffect(() => {
    if (!noteId || restoreCheckedForNoteIdRef.current === noteId) return;
    restoreCheckedForNoteIdRef.current = noteId;
    const pending = useMergePreviewDraftStore.getState().pendingByTargetId[noteId];
    if (pending) setPreviewRequest(pending.request);
  }, [noteId]);

  const chooseSources = useCallback(async (sourceIds: string[]): Promise<string | null> => {
    if (!note || sourceIds.length === 0) return null;
    // The merge preview reads the on-disk body, so unsaved text would be silently left out.
    if (!(await persistBeforeLeaving())) return unsavedTextBlockedMessage;
    setPreviewRequest({ target_note_id: note.id, source_note_ids: sourceIds });
    return null;
  }, [note, persistBeforeLeaving, unsavedTextBlockedMessage]);

  const mergeDialogs = (
    <>
      {pickerOpen && note && (
        <MergeDialog
          target={note}
          allNotes={allNotes}
          onClose={() => setPickerOpen(false)}
          onContinue={chooseSources}
        />
      )}
      {previewRequest && (
        <MergePreviewDialog
          key={`${previewRequest.target_note_id}:${previewRequest.source_note_ids.join(',')}`}
          request={previewRequest}
          notes={allNotes}
          onCommitted={onMerged}
          onClose={() => setPreviewRequest(null)}
          renderBodyActions={(controls) => <DraftWithAiButton controls={controls} />}
        />
      )}
    </>
  );

  return { openMergePicker: () => setPickerOpen(true), mergeDialogs };
}
