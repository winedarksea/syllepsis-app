// Split and Extract for the open note: their More-menu entries, dialogs, and the calls to core.
// Both save unsaved editor text first (core cuts the stored body, so it must match what the
// dialog previewed), and after a failure reload from disk so neither a retry nor an autosave works
// from text core may already have changed.

import { useCallback, useMemo, useState, type ReactNode, type RefObject } from 'react';
import type { OverflowMenuEntry, OverflowMenuItem } from '../components/OverflowMenu';
import { api } from '../lib/api';
import { noteStructureMayHaveChanged } from '../lib/bookOrderStore';
import { showToast } from '../lib/toastStore';
import type { NoteDto, NoteScreenMode } from '../types';
import { ExtractSelectionDialog, type ExtractRequestFromDialog, type ExtractSelection } from './ExtractSelectionDialog';
import { hasLifecycleLock } from './lockedDraft';
import type { OutlineHeadingRequest } from './outlineHeadingSplitPoint';
import { SplitDialog } from './SplitDialog';
import type { SplitPointWithExpectedText } from './splitOffset';
import { useRenderedBodySelection } from './useRenderedBodySelection';

const SELECT_TEXT_FIRST_MESSAGE = 'Select the text to move to a new note first.';

const loadHeadingSplitPoints = (body: string) => api.noteHeadingSplitPoints(body);

/** Why the note cannot be split or extracted from, or null when it can. */
function structureActionDisabledReason(note: NoteDto | null): string | null {
  if (!note) return 'No note is open';
  if (note.type === 'table' || note.type === 'picture' || note.type === 'drawing') return 'Only text notes can be split';
  if (note.pin_locked) return 'PIN-locked notes cannot be split';
  if (hasLifecycleLock(note)) return 'Locked notes cannot be split';
  return null;
}

export function useNoteStructureActions({
  note,
  mode,
  currentBodyRef,
  rawTextareaRef,
  flushPendingBody,
  persistBeforeLeaving,
  reloadFromDisk,
  unsavedTextBlockedMessage,
  onNoteRestructured,
  openNote,
}: {
  note: NoteDto | null;
  mode: NoteScreenMode;
  /** The editor's latest body text (read after `flushPendingBody`). */
  currentBodyRef: RefObject<string>;
  rawTextareaRef: RefObject<HTMLTextAreaElement | null>;
  flushPendingBody: () => void;
  /** False when unsaved text could not be saved; nothing may be cut then. */
  persistBeforeLeaving: () => Promise<boolean>;
  reloadFromDisk: () => Promise<void>;
  unsavedTextBlockedMessage: string;
  /** Show the shortened original (as saved) in the editor. */
  onNoteRestructured: (original: NoteDto) => void;
  openNote: (noteId: string) => void;
}): {
  structureMenuItems: OverflowMenuEntry[];
  /** The same actions for one heading of the outline; its split opens at that heading. */
  structureMenuItemsForHeading: (heading: OutlineHeadingRequest) => OverflowMenuEntry[];
  /** "Extract selection" on its own, for the toolbar's Insert menu. */
  extractSelectionItem: OverflowMenuItem;
  openSplitAtHeading: (heading: OutlineHeadingRequest) => void;
  splitDisabledReason: string | null;
  structureDialogs: ReactNode;
  placementWarnings: string[];
  dismissPlacementWarnings: () => void;
} {
  // Each dialog previews a snapshot of the body taken when it opened.
  const [splitDialog, setSplitDialog] = useState<{
    body: string; sourceCursorIndex: number | null; requestedHeading: OutlineHeadingRequest | null;
  } | null>(null);
  const [extractDialog, setExtractDialog] = useState<{ body: string; selection: ExtractSelection } | null>(null);
  // Ordering problems reported by a split or extract that did happen (both notes saved).
  const [placementWarnings, setPlacementWarnings] = useState<string[]>([]);
  const renderedSelectionText = useRenderedBodySelection();
  const dismissPlacementWarnings = useCallback(() => setPlacementWarnings([]), []);

  /** Save, run the core call, and apply its result; resolves to the dialog's error text. */
  const runAfterSaving = useCallback(async (
    applyCoreChange: (noteId: string) => Promise<{ original: NoteDto; placementWarnings: string[] }>,
  ): Promise<string | null> => {
    if (!note || structureActionDisabledReason(note)) return null;
    flushPendingBody();
    if (!(await persistBeforeLeaving())) return unsavedTextBlockedMessage;
    try {
      const result = await applyCoreChange(note.id);
      onNoteRestructured(result.original);
      setPlacementWarnings(result.placementWarnings);
      // The new note is placed after the original, so the cached order (and Next) is stale.
      noteStructureMayHaveChanged();
      return null;
    } catch (coreError) {
      await reloadFromDisk();
      return String(coreError);
    }
  }, [flushPendingBody, note, onNoteRestructured, persistBeforeLeaving, reloadFromDisk, unsavedTextBlockedMessage]);

  /** The body (and Source cursor) the split dialog previews. */
  const readSplitDialogSnapshot = useCallback((requestedHeading: OutlineHeadingRequest | null = null) => {
    const textarea = rawTextareaRef.current;
    return {
      body: currentBodyRef.current,
      sourceCursorIndex: mode === 'source' && textarea ? textarea.selectionStart : null,
      requestedHeading,
    };
  }, [currentBodyRef, mode, rawTextareaRef]);

  const handleSplit = useCallback(async (splitPoint: SplitPointWithExpectedText, secondTitle?: string) => {
    const error = await runAfterSaving(async (noteId) => {
      const result = await api.splitNote({
        note_id: noteId,
        split_at: splitPoint.splitAtUtf8Byte,
        expected_text_before_split: splitPoint.expectedTextBeforeSplit,
        expected_text_after_split: splitPoint.expectedTextAfterSplit,
        second_title: secondTitle || null,
      });
      return { original: result.first, placementWarnings: result.placement_warnings ?? [] };
    });
    // The editor reloaded from disk after a refusal (e.g. the note changed since the dialog
    // opened), so the dialog moves to that text: choosing again then cuts what is stored.
    if (error) setSplitDialog((current) => current && readSplitDialogSnapshot());
    return error;
  }, [readSplitDialogSnapshot, runAfterSaving]);

  const handleExtract = useCallback((request: ExtractRequestFromDialog) => runAfterSaving(async (noteId) => {
    const result = await api.extractNoteRange({
      note_id: noteId,
      range_start: request.rangeStartUtf8Byte,
      range_end: request.rangeEndUtf8Byte,
      expected_text: request.expectedText,
      new_title: request.newTitle || null,
    });
    showToast({
      kind: 'success',
      message: `Moved to “${result.extracted.title}”`,
      action: { label: 'Open', accessibleLabel: `Open “${result.extracted.title}”`, onAction: () => openNote(result.extracted.id) },
    });
    return { original: result.source, placementWarnings: result.placement_warnings ?? [] };
  }), [openNote, runAfterSaving]);

  const openSplitDialog = useCallback((requestedHeading: OutlineHeadingRequest | null = null) => {
    flushPendingBody();
    setSplitDialog(readSplitDialogSnapshot(requestedHeading));
  }, [flushPendingBody, readSplitDialogSnapshot]);

  const openExtractDialog = useCallback(() => {
    flushPendingBody();
    const textarea = rawTextareaRef.current;
    let selection: ExtractSelection | null = null;
    if (mode === 'source' && textarea) {
      const range = { start: textarea.selectionStart, end: textarea.selectionEnd };
      if (currentBodyRef.current.slice(range.start, range.end).trim()) selection = { kind: 'source_range', range };
    } else {
      const text = renderedSelectionText();
      if (text.trim()) selection = { kind: 'rendered_text', text };
    }
    if (!selection) {
      showToast({ kind: 'info', message: SELECT_TEXT_FIRST_MESSAGE });
      return;
    }
    setExtractDialog({ body: currentBodyRef.current, selection });
  }, [currentBodyRef, flushPendingBody, mode, rawTextareaRef, renderedSelectionText]);

  const disabledReason = structureActionDisabledReason(note);
  const extractMenuItem = useMemo<OverflowMenuItem>(() => ({
    key: 'extract', icon: 'output', label: 'Extract selection', onSelect: openExtractDialog, disabled: disabledReason !== null,
    title: disabledReason ?? 'Move the selected text to a new note, leaving a link here',
  }), [disabledReason, openExtractDialog]);
  const structureMenuItems = useMemo<OverflowMenuEntry[]>(() => [
    {
      key: 'split', icon: 'call_split', label: 'Split', onSelect: () => openSplitDialog(), disabled: disabledReason !== null,
      title: disabledReason ?? (mode === 'source' ? 'Split this note at the cursor or before a heading' : 'Split this note before a heading'),
    },
    extractMenuItem,
  ], [disabledReason, extractMenuItem, mode, openSplitDialog]);
  const structureMenuItemsForHeading = useCallback((heading: OutlineHeadingRequest): OverflowMenuEntry[] => [
    {
      key: 'split-before-heading', icon: 'call_split', label: 'Split before this heading…',
      onSelect: () => openSplitDialog(heading), disabled: disabledReason !== null, title: disabledReason ?? undefined,
    },
    extractMenuItem,
  ], [disabledReason, extractMenuItem, openSplitDialog]);

  const structureDialogs = (
    <>
      {splitDialog && (
        <SplitDialog
          body={splitDialog.body}
          sourceCursorIndex={splitDialog.sourceCursorIndex}
          requestedHeading={splitDialog.requestedHeading}
          loadHeadingSplitPoints={loadHeadingSplitPoints}
          onClose={() => setSplitDialog(null)}
          onSplit={handleSplit}
        />
      )}
      {extractDialog && (
        <ExtractSelectionDialog
          body={extractDialog.body}
          selection={extractDialog.selection}
          sourceTitle={note?.title ?? ''}
          onClose={() => setExtractDialog(null)}
          onExtract={handleExtract}
        />
      )}
    </>
  );

  return {
    structureMenuItems,
    structureMenuItemsForHeading,
    extractSelectionItem: extractMenuItem,
    openSplitAtHeading: openSplitDialog,
    splitDisabledReason: disabledReason,
    structureDialogs,
    placementWarnings,
    dismissPlacementWarnings,
  };
}
