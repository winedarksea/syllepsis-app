// Unified note editor: handles all note types in one component.
// Text types use Lexical rich text or a raw markdown textarea.
// Table type uses an editable grid or a raw CSV textarea.
// The top toolbar, meta panel, LLM tools, and save logic are always shared.

import { useCallback, useEffect, useId, useImperativeHandle, useMemo, useRef, useState, type Ref } from 'react';
import { categoriesForPickers } from '../lib/categoryVisibility';
import { LexicalComposer, type InitialConfigType } from '@lexical/react/LexicalComposer';
import { RichTextPlugin } from '@lexical/react/LexicalRichTextPlugin';
import { LexicalErrorBoundary } from '@lexical/react/LexicalErrorBoundary';
import { ContentEditable } from '@lexical/react/LexicalContentEditable';
import { HistoryPlugin } from '@lexical/react/LexicalHistoryPlugin';
import { OnChangePlugin } from '@lexical/react/LexicalOnChangePlugin';
import { ListPlugin } from '@lexical/react/LexicalListPlugin';
import { MarkdownShortcutPlugin } from '@lexical/react/LexicalMarkdownShortcutPlugin';
import type { Transformer } from '@lexical/markdown';
import { HeadingNode, QuoteNode } from '@lexical/rich-text';
import { ListNode, ListItemNode } from '@lexical/list';
import { CodeNode, CodeHighlightNode } from '@lexical/code-core';
import { LinkNode } from '@lexical/link';
import { $getRoot } from 'lexical';
import type { EditorState, LexicalEditor } from 'lexical';
import { CategoryNode } from './nodes/CategoryNode';
import { ClozeNode } from './nodes/ClozeNode';
import { PluginBlockNode } from './nodes/PluginBlockNode';
import { PipeTableNode } from './nodes/PipeTableNode';
import { $exportNoteMarkdown, noteMarkdownTransformers } from './noteMarkdown';
import { Toolbar } from './Toolbar';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { useWorkspaceNoticeStore } from '../workspaceNoticeStore';
import { refreshCategoriesIfNoteNamesNewOne } from '../lib/categoryRefreshAfterSave';
import { EditorHeader } from './EditorHeader';
import { EditorHeading } from './EditorHeading';
import { useCompactEditorLayout } from './useCompactEditorLayout';
import { useNoteBackNavigation } from './useNoteBackNavigation';
import { MarkdownRenderer } from '../components/MarkdownRenderer';
import { detectAccidentalWholeNoteCodeFence } from '../lib/wholeNoteFence';
import { isPinRequiredError, usePinLockStore } from '../lib/pinLock';
import { listen } from '@tauri-apps/api/event';
import type {
  MergeNotesResult, NoteDto, NoteNeighbors, NoteScreenMode, NoteSyncActivity, NoteUpdatedPayload,
  TableData,
} from '../types';
import { RelatedCarousel } from '../components/RelatedCarousel';
import { OverlapBanner } from './OverlapBanner';
import { MetaPanel } from './MetaPanel';
import { LlmToolsMenu } from './LlmToolsMenu';
import { CommentaryPanel } from './CommentaryPanel';
import { DrawingEditor } from './DrawingEditor';
import { clampFindIndex, findLiteralMatches } from './find';
import { useSerializedSave } from './serializedSave';
import { parseCsvForSave, rowsToCsv } from './tableCsv';
import { TableGridEditor } from './TableGridEditor';
import { useTableCellsSaveState } from './useTableCellsSaveState';
import {
  sourceTextCanBecomeTableRows,
  TABLE_SOURCE_TEXT_NOT_FROM_CSV_MESSAGE,
  tableRowsFromDisk,
  type SourceTextOrigin,
} from './tableSourceText';
import { StaleTableDataError } from '../lib/tableDataSaveErrors';
import { useMergeFlow } from './useMergeFlow';
import { SplitDialog } from './SplitDialog';
import { hasLifecycleLock, readLockedDraft, removeLockedDraft, writeLockedDraft } from './lockedDraft';
import { useUnsavedEditRecoveryStore, type UnsavedEditRecovery } from './unsavedEditRecovery';
import { bodyAsStoredOnDisk } from './storedBody';
import {
  AutocompletePlugin, InitBodyPlugin, LexicalFindPlugin, SaveShortcutPlugin,
} from './editorLexicalPlugins';
import {
  BodyStats, FindBar, PinLockedPlaceholder, centerTextareaSelection, displayNeighbor, isImageObjectType,
} from './EditorChrome';
import { useNotesChangedExternally } from '../lib/useNotesChangedExternally';
import { storedNoteDiffersFromBaselines } from './externalNoteChange';
import { applyPersistedPlacement, type PersistedPlacement } from './persistedPlacement';
import { consumeOwnNoteUpdate } from '../lib/ownNoteUpdates';
import { requestConfirmation } from '../lib/confirmDialogStore';
import { markNoteBodyVisible } from '../lib/ipcTiming';
import { SECONDARY_LOAD_PRIORITY, useDeferredNoteSecondaryLoads } from './useDeferredNoteSecondaryLoads';
import { useLazyNoteTitles } from './useLazyNoteTitles';
import { recordNoteSavedWhileListHeld } from '../lib/heldListViewStore';
import { useRecordNoteOpen } from '../lib/useRecordNoteOpen';
import {
  bookOrderIsFresh, neighborsInBookOrder, noteStructureMayHaveChanged, recordSavedNoteInBookOrder,
  refreshBookOrder, useBookOrderStore,
} from '../lib/bookOrderStore';
import './Editor.css';
import './EditorLayout.css';

const NO_NEIGHBORS: NoteNeighbors = { previous: null, next: null };

const UNSAVED_TEXT_BLOCKED_ACTION_MESSAGE =
  'Your unsaved changes could not be saved, so nothing was changed. Your text is still in the editor.';

const NOTE_CHANGED_ELSEWHERE_MESSAGE =
  'This note changed outside the editor while you had unsaved changes. Choose a version above before saving.';

/** Mirrors syllepsis_tauri::commands::llm::queued_jobs::NOTE_UPDATED_EVENT. */
const NOTE_UPDATED_EVENT = 'note-updated';

const PIN_RELOCKED_UNSAVED_MESSAGE =
  'The PIN session locked before your changes were saved. They are still here: unlock to save them.';

// ── Editor ─────────────────────────────────────────────────────────────────────

export interface EditorBookSwitchHandle {
  saveBeforeSwitch: () => Promise<boolean>;
}

interface Props {
  noteId: string;
  initialMode?: NoteScreenMode;
  bookSwitchRef?: Ref<EditorBookSwitchHandle>;
}

// Keyed by note id so every note gets a fresh editor instance. Reusing one instance across notes
// let a late save or the unmount flush pair one note's id with another note's title, body, table
// rows, or drawing, and write that mix to disk.
export function Editor(props: Props) {
  return <NoteEditor key={props.noteId} {...props} />;
}

/** Shown when the backend restored the body from an older copy (`NoteDto.body_recovered_from_stale_copy`). */
const STALE_COPY_RECOVERY_NOTICE =
  "This note's body was recovered from an older copy because the newest copy could not be read. Check it before editing.";

function NoteEditor({ noteId, initialMode = 'edit', bookSwitchRef }: Props) {
  const { compact, observeEditorWidth } = useCompactEditorLayout();
  const [compactToolsHost, setCompactToolsHost] = useState<HTMLDivElement | null>(null);
  const detailsId = useId();
  const detailsRef = useRef<HTMLDivElement>(null);
  const [detailsOpen, setDetailsOpen] = useState(false);
  const moreButtonRef = useRef<HTMLButtonElement>(null);
  const focusMoreButton = useCallback(() => moreButtonRef.current?.focus({ preventScroll: true }), []);
  const [aiToolsOpen, setAiToolsOpen] = useState(false);
  const {
    closeEditor, openEditor, setCategories, setActiveCategory, setView, categories,
    pluginRenderLanguages, pluginsLoaded, noteReloadSignal, commentaryFocusId, clearCommentaryFocus,
    editorFocusMode, setEditorFocusMode, setSidebarOpen, setDesktopSidebarCollapsed,
    notifyLlmJobSubmitted, bumpNoteSaved,
  } = useStore();

  // Map plugin-claimed code languages to a rendered PluginBlockNode; all other code fences keep
  // the built-in behavior. Used for both import (init) and export (save) so the markdown round-trips.
  const transformers = useMemo<Transformer[]>(
    () => noteMarkdownTransformers(pluginRenderLanguages),
    [pluginRenderLanguages],
  );
  const transformersRef = useRef(transformers);
  transformersRef.current = transformers;
  const [note, setNote] = useState<NoteDto | null>(null);
  const noteRef = useRef<NoteDto | null>(null);
  noteRef.current = note;
  // The note as last read from or written to disk. The book-order cache compares saves against
  // this, not `noteRef`: a MetaPanel edit (categories, position) is already in `noteRef` before
  // the save that persists it.
  const lastPersistedNoteRef = useRef<NoteDto | null>(null);
  const [title, setTitle] = useState('');
  const [summary, setSummary] = useState('');
  const [body, setBody] = useState('');
  const [reloadKey, setReloadKey] = useState(0);
  const [mode, setMode] = useState<NoteScreenMode>(initialMode);
  const [rawText, setRawText] = useState('');
  // Written together with `rawText` (never render-synced) so a save in the same task as a
  // keystroke reads it; the origin says whether a table may turn this text into rows.
  const rawTextRef = useRef('');
  const rawTextOriginRef = useRef<SourceTextOrigin>('note_body');
  const applyRawText = useCallback((text: string, origin: SourceTextOrigin) => {
    rawTextRef.current = text;
    rawTextOriginRef.current = origin;
    setRawText(text);
  }, []);
  const [currentBody, setCurrentBodyState] = useState('');
  // `currentBodyRef` mirrors `currentBody` synchronously. It exists because the callbacks that
  // persist the note (save, switchMode, submitProposal) first force the debounced markdown
  // conversion via `flushPendingBody`, and that conversion only schedules a React state update:
  // their closure copy of `currentBody` is still the pre-flush text, so persisting it would drop
  // the user's most recent keystrokes. Always write through `applyCurrentBody` so the ref and the
  // state can never diverge, and read the ref (never the closure state) after a flush.
  const currentBodyRef = useRef('');
  const applyCurrentBody = useCallback((nextBody: string) => {
    currentBodyRef.current = nextBody;
    setCurrentBodyState(nextBody);
  }, []);
  const rawTextareaRef = useRef<HTMLTextAreaElement | null>(null);
  const [dirty, setDirty] = useState(false);
  const [revision, setRevision] = useState(0);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Ordering problems reported by a split that did happen (both halves saved).
  const [splitPlacementWarnings, setSplitPlacementWarnings] = useState<string[]>([]);
  const [noteActivity, setNoteActivity] = useState<NoteSyncActivity | null>(null);
  const [imageData, setImageData] = useState<string | null>(null);
  const [charCount, setCharCount] = useState<number | null>(null);
  const [findOpen, setFindOpen] = useState(false);
  const [findPattern, setFindPattern] = useState('');
  const [findIndex, setFindIndex] = useState(0);
  const [editModeSearchText, setEditModeSearchText] = useState('');
  const [findHasNavigated, setFindHasNavigated] = useState(false);
  const [findNavigationRequest, setFindNavigationRequest] = useState(0);
  const [splitDialogOpen, setSplitDialogOpen] = useState(false);
  const [forking, setForking] = useState(false);
  const [commentaryOpen, setCommentaryOpen] = useState(false);
  const [commentaryCount, setCommentaryCount] = useState(0);
  const [proposalDraftDirty, setProposalDraftDirty] = useState(false);
  const [submittingProposal, setSubmittingProposal] = useState(false);
  const [unlockDelayHours, setUnlockDelayHours] = useState(24);
  // Collapsed to its one-line bar at every width so the note body gets the vertical space.
  const [relatedNotesCollapsed, setRelatedNotesCollapsed] = useState(true);

  // Set when the table's cells could not be read: the grid stays read-only and saves skip the
  // cells, because the first edit to an empty stand-in grid would overwrite the real file.
  const [tableLoadError, setTableLoadError] = useState<string | null>(null);
  const tableLoadFailedRef = useRef(false);
  const {
    rows,
    readLatestRows,
    showRows,
    editRows,
    staleTableConflict,
    setStaleTableConflict,
    recordCellsLoaded,
    markCellsEdited,
    snapshotCellsForSave,
    recordCellsSaved,
    acceptChangedFileForOverwrite,
  } = useTableCellsSaveState();
  // Every path that shows a table's cells from disk goes through these two, so the grid, the
  // source text and the revision the next save expects always describe the same file.
  const showTableCellsFromDisk = useCallback((data: TableData) => {
    const rowsFromDisk = tableRowsFromDisk(data);
    tableLoadFailedRef.current = false;
    setTableLoadError(null);
    recordCellsLoaded(rowsFromDisk, data.csv_revision);
    applyRawText(rowsToCsv(rowsFromDisk), 'table_csv');
  }, [applyRawText, recordCellsLoaded]);
  const showTableCellsLoadFailure = useCallback((message: string) => {
    tableLoadFailedRef.current = true;
    setTableLoadError(message);
    recordCellsLoaded([], null);
    applyRawText('', 'note_body');
  }, [applyRawText, recordCellsLoaded]);
  // True after the PIN session relocked while this note had unsaved plaintext edits: the key is
  // gone, so they cannot be encrypted and saved until the user unlocks again.
  const [pinRelockedWithUnsavedEdits, setPinRelockedWithUnsavedEdits] = useState(false);
  // Set when the note changed on disk while this editor had unsaved text; saves pause until the
  // user keeps their version or loads the new one.
  const [noteChangedElsewhereWhileDirty, setNoteChangedElsewhereWhileDirtyState] = useState(false);
  const noteChangedElsewhereWhileDirtyRef = useRef(false);
  const setNoteChangedElsewhereWhileDirty = useCallback((changed: boolean) => {
    noteChangedElsewhereWhileDirtyRef.current = changed;
    setNoteChangedElsewhereWhileDirtyState(changed);
  }, []);
  // Edit revision as of the last clean point, so a keystroke React has not rendered yet (dirtyRef
  // lags a render) still counts as unsaved text.
  const editRevisionAtLastCleanRef = useRef(0);
  // Last save failure, read by the unmount flush (whose component can no longer show it).
  const lastSaveErrorRef = useRef<string | null>(null);
  const pendingRecovery = useUnsavedEditRecoveryStore((state) => state.recoveriesByNoteId[noteId]);
  const recordFailedFinalSave = useUnsavedEditRecoveryStore((state) => state.recordFailedFinalSave);
  const discardRecovery = useUnsavedEditRecoveryStore((state) => state.discardRecovery);

  const bookPath = useStore((state) => state.book?.path ?? null);
  const showWorkspaceNotice = useWorkspaceNoticeStore((state) => state.showWorkspaceNotice);
  const clearNoticeForOtherNote = useWorkspaceNoticeStore((state) => state.clearNoticeForOtherNote);
  // Called once per fetch of the note, never per render. Saving re-encrypts the body, so the user
  // must see that a recovered body may be stale before they edit it. The notice is tagged with the
  // note so it does not linger (and mislead) after the user moves to another note.
  const noticeIfBodyRecoveredFromStaleCopy = useCallback((loaded: NoteDto) => {
    clearNoticeForOtherNote(loaded.id);
    if (loaded.body_recovered_from_stale_copy && bookPath) {
      showWorkspaceNotice(bookPath, STALE_COPY_RECOVERY_NOTICE, loaded.id);
    }
  }, [bookPath, clearNoticeForOtherNote, showWorkspaceNotice]);

  // Fetches the note (and a table's cells) and shows it, replacing the editor contents. Returns
  // false without touching the editor when `stillWanted` says the result is no longer wanted.
  const loadNoteIntoEditor = useCallback(async (
    modeAfterLoad: NoteScreenMode,
    stillWanted: () => boolean = () => true,
  ): Promise<boolean> => {
    const n = await api.getNote(noteId);
    let tableData: TableData | null = null;
    let tableError: string | null = null;
    if (n.type === 'table') {
      // Read before the note is shown so the grid is never editable with stand-in rows.
      try {
        tableData = await api.readTableData(noteId);
      } catch (loadError) {
        tableError = String(loadError);
      }
    }
    if (!stillWanted()) return false;
    const restoredDraft = hasLifecycleLock(n) ? readLockedDraft(n) : null;
    const displayedBody = restoredDraft ?? n.body;
    if (tableData) {
      showTableCellsFromDisk(tableData);
    } else if (tableError !== null) {
      showTableCellsLoadFailure(tableError);
    } else {
      tableLoadFailedRef.current = false;
      setTableLoadError(null);
      recordCellsLoaded([], null);
      applyRawText(displayedBody, 'note_body');
    }
    lastPersistedNoteRef.current = n;
    setNote(n);
    setTitle(n.title);
    setSummary(n.summary);
    setBody(displayedBody);
    applyCurrentBody(displayedBody);
    setEditModeSearchText(displayedBody);
    setProposalDraftDirty(restoredDraft !== null && restoredDraft !== n.body);
    setMode(modeAfterLoad);
    noticeIfBodyRecoveredFromStaleCopy(n);
    return true;
  }, [applyCurrentBody, applyRawText, noteId, noticeIfBodyRecoveredFromStaleCopy, recordCellsLoaded,
    showTableCellsFromDisk, showTableCellsLoadFailure]);

  // The one place a newly opened note finishes loading (a reload after an external change goes
  // through reloadFromDisk instead), so every open route is counted here.
  const recordNoteOpen = useRecordNoteOpen();
  useEffect(() => {
    loadNoteIntoEditor(initialMode)
      .then((loaded) => { if (loaded) recordNoteOpen(noteId); })
      .catch((e) => setError(String(e)));
  }, [initialMode, loadNoteIntoEditor, noteId, recordNoteOpen]);

  const pinLockUnlocked = usePinLockStore((s) => s.status?.unlocked ?? false);

  const { noteTitles, requestNoteTitles } = useLazyNoteTitles();

  // True once the note's body (or its placeholder) is on screen; secondary loads wait for it.
  const [bodyVisible, setBodyVisible] = useState(false);
  const reportBodyRendered = useCallback(() => setBodyVisible(true), []);
  useEffect(() => {
    if (!note) return;
    // Read mode shows text notes through MarkdownRenderer, which reports its own first paint.
    const readModeRendersMarkdown = mode === 'read'
      && !(note.pin_locked && !note.unlocked)
      && note.type !== 'picture' && note.type !== 'drawing';
    if (!readModeRendersMarkdown) setBodyVisible(true);
  }, [mode, note]);
  useEffect(() => {
    if (bodyVisible) markNoteBodyVisible(noteId);
  }, [bodyVisible, noteId]);
  const secondaryLoadQueue = useDeferredNoteSecondaryLoads(noteId, bodyVisible);

  useEffect(() => {
    if (!secondaryLoadQueue) return;
    const cancelLoads = [
      secondaryLoadQueue.enqueue(SECONDARY_LOAD_PRIORITY.commentaryCount, () => api.listCommentary(noteId)
        .then((items) => setCommentaryCount(items.length))
        .catch(() => setCommentaryCount(0))),
      secondaryLoadQueue.enqueue(SECONDARY_LOAD_PRIORITY.syncActivity, () => api.noteSyncActivity(noteId)
        .then(setNoteActivity)
        .catch(() => {})),
    ];
    return () => cancelLoads.forEach((cancelLoad) => cancelLoad());
  }, [noteId, secondaryLoadQueue]);

  // Prev/Next come from the cached book order. A stale order keeps serving (it is almost always
  // still right) while a fresh one is read off the switch path.
  const bookOrder = useBookOrderStore((state) => (state.bookPath === bookPath ? state.order : null));
  const bookOrderFresh = useBookOrderStore((state) => bookOrderIsFresh(state, bookPath));
  const neighbors = useMemo<NoteNeighbors>(
    () => (bookOrder ? neighborsInBookOrder(bookOrder, noteId) : NO_NEIGHBORS),
    [bookOrder, noteId],
  );
  // Hidden categories stay out of the pickers, but the note's own categories and its "under
  // category" target always show, so the current value is never blank.
  const noteCategories = note?.categories;
  const priorCategory = note?.prior && 'category' in note.prior.target ? note.prior.target.category : null;
  const pickerCategories = useMemo(
    () => categoriesForPickers(categories, [...(noteCategories ?? []), ...(priorCategory ? [priorCategory] : [])]),
    [categories, noteCategories, priorCategory],
  );
  useEffect(() => {
    if (!secondaryLoadQueue || bookOrderFresh || bookPath === null) return;
    return secondaryLoadQueue.enqueue(SECONDARY_LOAD_PRIORITY.bookOrder, () => refreshBookOrder(bookPath));
  }, [bookOrderFresh, bookPath, secondaryLoadQueue]);

  useEffect(() => {
    if (!commentaryFocusId) return;
    setCommentaryOpen(true);
  }, [commentaryFocusId]);

  // Fetch configured unlock delay when the note is locked so CommentaryPanel can show accurate times.
  useEffect(() => {
    if (!note?.metadata.lifecycle?.lock || note.metadata.lifecycle.lock === 'none') return;
    api.policyOverview().then((p) => setUnlockDelayHours(p.unlock_delay_hours)).catch(() => {});
  }, [note?.metadata.lifecycle?.lock]);

  useEffect(() => {
    // Reset stale preview immediately while the replacement asset loads.
    setImageData(null);
    if (!note?.asset) return;
    api.assetData(note.asset.uuid).then(setImageData).catch((e) => setError(String(e)));
  }, [note?.asset]);

  // Bumped synchronously (React state lags a render) so an in-flight save can tell whether the
  // user edited after its content snapshot.
  const editRevisionRef = useRef(0);
  const markDirty = useCallback(() => {
    editRevisionRef.current += 1;
    setDirty(true);
    setRevision((r) => r + 1);
  }, []);

  const handleMetaChange = useCallback((next: NoteDto) => {
    setNote(next);
    markDirty();
  }, [markDirty]);

  useEffect(() => {
    applyCurrentBody(body);
  }, [applyCurrentBody, body]);

  // Live refs so save/autosave callbacks don't need frequent rebinding.
  const modeRef = useRef<NoteScreenMode>('read');
  modeRef.current = mode;
  // Tracks lock state so handleEditorChange can check it without stale closures.
  const isLockedRef = useRef(false);
  isLockedRef.current = hasLifecycleLock(note);

  // Serializing the whole document to markdown (and walking every text node for the find-in-note
  // index) is O(document size), so doing it synchronously on every keystroke is the dominant cost
  // of typing in a large note. Coalesce it: keep only the latest EditorState in a ref and convert
  // at most once per short pause, not once per keystroke. `flushPendingBody` lets any code path
  // that needs the *current* markdown right now (save, in particular) force that conversion
  // immediately, so a save can never observe a stale body regardless of debounce timing.
  const pendingEditorStateRef = useRef<EditorState | null>(null);
  const bodyComputeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Returns the markdown it flushed, or null when nothing was pending. Callers that need the
  // latest body should prefer `readLatestBodyMarkdown` below.
  const flushPendingBody = useCallback((): string | null => {
    if (bodyComputeTimerRef.current) {
      clearTimeout(bodyComputeTimerRef.current);
      bodyComputeTimerRef.current = null;
    }
    const state = pendingEditorStateRef.current;
    if (!state) return null;
    pendingEditorStateRef.current = null;
    let flushedMarkdown: string | null = null;
    state.read(() => {
      const markdown = $exportNoteMarkdown(transformersRef.current);
      const editorPlainText = $getRoot().getAllTextNodes().map((node) => node.getTextContent()).join('');
      flushedMarkdown = markdown;
      applyCurrentBody(markdown);
      setEditModeSearchText(editorPlainText);
      const currentNote = noteRef.current;
      if (currentNote && hasLifecycleLock(currentNote)) {
        writeLockedDraft(currentNote, markdown);
      }
    });
    return flushedMarkdown;
  }, [applyCurrentBody]);

  // The single safe way to obtain the body markdown including keystrokes the coalescing timer
  // hasn't converted yet: flush, then fall back to the ref (not the closure state, which is one
  // render behind any flush that just happened).
  const readLatestBodyMarkdown = useCallback(
    () => flushPendingBody() ?? currentBodyRef.current,
    [flushPendingBody],
  );

  const handleEditorChange = useCallback((state: EditorState, _editor: LexicalEditor, tags: Set<string>) => {
    pendingEditorStateRef.current = state;
    if (bodyComputeTimerRef.current) clearTimeout(bodyComputeTimerRef.current);
    bodyComputeTimerRef.current = setTimeout(flushPendingBody, 250);
    if (!tags.has('init-body')) {
      if (isLockedRef.current) {
        // Body edits on locked notes are held as drafts — don't trigger autosave.
        setProposalDraftDirty(true);
      } else {
        markDirty();
      }
    }
  }, [markDirty, setProposalDraftDirty, flushPendingBody]);
  const noteTypeRef = useRef<string>('');
  if (note) noteTypeRef.current = note.type;
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
  // Drawing: getSvg function exposed by DrawingEditor (null when not mounted).
  const drawingSvgRef = useRef<(() => Promise<string | null>) | null>(null);

  // PIN-locked notes (privacy-security.md "PIN-Locked Notes"): re-fetch once the session unlocks
  // while this note's placeholder is showing, so the real content appears without a manual reload.
  // Summary and body could not be edited while hidden, so they come from disk; a title typed while
  // locked is unsaved user text and is kept. A lifecycle-lock draft (kept in localStorage under the
  // decrypted body) is shown again, as on a normal open.
  useEffect(() => {
    if (!note || !note.pin_locked || note.unlocked || !pinLockUnlocked) return;
    api.getNote(noteId).then(async (n) => {
      const restoredDraft = hasLifecycleLock(n) ? readLockedDraft(n) : null;
      const displayedBody = restoredDraft ?? n.body;
      if (n.type === 'table') {
        // The cells may not have been readable while hidden; show them from disk, not the body.
        try {
          showTableCellsFromDisk(await api.readTableData(noteId));
        } catch (loadError) {
          showTableCellsLoadFailure(String(loadError));
        }
      } else {
        applyRawText(displayedBody, 'note_body');
      }
      lastPersistedNoteRef.current = n;
      setNote(n);
      if (!dirtyRef.current) setTitle(n.title);
      setSummary(n.summary);
      setBody(displayedBody);
      applyCurrentBody(displayedBody);
      setEditModeSearchText(displayedBody);
      setProposalDraftDirty(restoredDraft !== null && restoredDraft !== n.body);
      setReloadKey((key) => key + 1);
      noticeIfBodyRecoveredFromStaleCopy(n);
    }).catch(() => {});
  }, [applyCurrentBody, applyRawText, pinLockUnlocked, note, noteId, noticeIfBodyRecoveredFromStaleCopy,
    showTableCellsFromDisk, showTableCellsLoadFailure]);

  const titleRef = useRef(title);
  titleRef.current = title;
  const summaryTextRef = useRef(summary);
  summaryTextRef.current = summary;

  // Every input is read through refs, not this render's closure: a queued trailing save starts in
  // the same microtask the previous save settles in, before React re-renders with the note that
  // save returned, so closure values would send a stale baseline body.
  const persistLatestNoteContent = useCallback(async (): Promise<boolean> => {
    const noteAtSnapshot = noteRef.current;
    if (!noteAtSnapshot) return false;
    if (noteChangedElsewhereWhileDirtyRef.current) {
      lastSaveErrorRef.current = NOTE_CHANGED_ELSEWHERE_MESSAGE;
      setError(NOTE_CHANGED_ELSEWHERE_MESSAGE);
      return false;
    }
    // Capture all content synchronously, before the first await: the save queue compares edit
    // revisions against this exact moment to decide whether the note can be marked clean.
    // Flushing guarantees keystrokes the coalescing timer hasn't converted yet are included.
    const latestBodyMarkdown = readLatestBodyMarkdown();
    const editRevisionAtSnapshot = editRevisionRef.current;
    const titleAtSnapshot = titleRef.current;
    const summaryAtSnapshot = summaryTextRef.current;
    const noteType = noteTypeRef.current;
    const editingSourceText = modeRef.current === 'source';
    const rawTextAtSnapshot = rawTextRef.current;
    // Rows and edit counter in one read, so the edits marked saved are exactly the rows sent.
    const tableCellsSnapshot = snapshotCellsForSave();
    let tableRowsAtSnapshot = tableCellsSnapshot.gridRows;
    // A table whose cells never loaded keeps only its title/summary saveable, and a title- or
    // summary-only save leaves the CSV alone: rewriting it from the grid could undo a change made
    // to the file since the grid loaded.
    const saveTableCells = noteType === 'table'
      && !tableLoadFailedRef.current
      && tableCellsSnapshot.cellsEditedSinceLastSave
      && tableCellsSnapshot.expectedCsvRevision !== null;
    if (saveTableCells && editingSourceText) {
      // Source mode edits only rawText; saving the grid rows would silently drop the typed CSV.
      const parsedCsv = sourceTextCanBecomeTableRows(rawTextOriginRef.current)
        ? parseCsvForSave(rawTextAtSnapshot)
        : { ok: false as const, error: TABLE_SOURCE_TEXT_NOT_FROM_CSV_MESSAGE };
      if (!parsedCsv.ok) {
        lastSaveErrorRef.current = parsedCsv.error;
        setError(parsedCsv.error);
        return false;
      }
      tableRowsAtSnapshot = parsedCsv.rows;
    }
    const exportDrawingSvg = noteType === 'drawing' ? drawingSvgRef.current : null;
    // Called now (not after an await) so the exporter reads the canvas as of the snapshot. It
    // rejects on export failure, which keeps the drawing dirty via the catch below.
    const drawingSvgExport = exportDrawingSvg ? exportDrawingSvg() : null;
    setSaving(true);
    setError(null);
    try {
      if (noteType === 'table') {
        if (saveTableCells && tableCellsSnapshot.expectedCsvRevision !== null) {
          const savedCsvRevision = await api.saveTableData(
            noteId,
            tableRowsAtSnapshot,
            tableCellsSnapshot.expectedCsvRevision,
          );
          recordCellsSaved(tableCellsSnapshot, savedCsvRevision);
        }
        const updated = await api.updateNote({
          ...noteAtSnapshot,
          title: titleAtSnapshot,
          summary: summaryAtSnapshot,
          body: '',
        });
        recordSavedNoteInBookOrder(lastPersistedNoteRef.current ?? noteAtSnapshot, updated);
        lastPersistedNoteRef.current = updated;
        recordNoteSavedWhileListHeld(updated);
        noteRef.current = updated;
        setNote(updated);
      } else if (drawingSvgExport) {
        const svg = await drawingSvgExport;
        let latestNote = noteAtSnapshot;
        if (svg) {
          latestNote = await api.saveDrawingSvg(noteId, svg);
          // Sync body link list (best-effort, no throw on failure).
          const syncFn = (drawingSvgRef as unknown as { _syncLinks?: (noteForSync: NoteDto) => Promise<NoteDto> })._syncLinks;
          if (syncFn) {
            const noteBeforeLinkSync = latestNote;
            latestNote = await syncFn(noteBeforeLinkSync).catch(() => noteBeforeLinkSync);
          }
        }
        // Also persist title/summary changes.
        const metaUpdated = await api.updateNote({
          ...latestNote,
          title: titleAtSnapshot,
          summary: summaryAtSnapshot,
          baseline_body: bodyAsStoredOnDisk(latestNote.body),
        });
        recordSavedNoteInBookOrder(lastPersistedNoteRef.current ?? noteAtSnapshot, metaUpdated);
        lastPersistedNoteRef.current = metaUpdated;
        recordNoteSavedWhileListHeld(metaUpdated);
        noteRef.current = metaUpdated;
        setNote(metaUpdated);
        setBody(metaUpdated.body);
        applyCurrentBody(metaUpdated.body);
      } else {
        // Locked notes: send back the stored body so the draft stays local.
        const isNoteLocked = hasLifecycleLock(noteAtSnapshot);
        const nextBody = isNoteLocked
          ? noteAtSnapshot.body
          : (editingSourceText ? rawTextAtSnapshot : latestBodyMarkdown);
        const updated = await api.updateNote({
          ...noteAtSnapshot,
          title: titleAtSnapshot,
          summary: summaryAtSnapshot,
          body: nextBody,
          // The body this editor last knew to be on disk. If it no longer matches what's
          // actually there, the backend merges through the CRDT layer instead of overwriting.
          // Normalized because core compares it with the file as read back (one trailing newline
          // dropped), while the note it returns from a save still carries the body as sent.
          baseline_body: bodyAsStoredOnDisk(noteAtSnapshot.body),
        });
        recordSavedNoteInBookOrder(lastPersistedNoteRef.current ?? noteAtSnapshot, updated);
        lastPersistedNoteRef.current = updated;
        recordNoteSavedWhileListHeld(updated);
        // Only a real difference (beyond that newline) means core merged a concurrent change.
        const backendMergedBody = !isNoteLocked
          && bodyAsStoredOnDisk(updated.body) !== bodyAsStoredOnDisk(nextBody);
        if (backendMergedBody && editRevisionRef.current !== editRevisionAtSnapshot) {
          // The user typed while this save ran. Showing the merged body would wipe that text, so
          // keep it on screen (the note stays dirty). The trailing save's ancestor is the text
          // this save sent: core then merges the disk copy (that text plus the concurrent change)
          // with the editor (that text plus the newer typing), so each edit lands exactly once.
          // The pre-save baseline would make this save's own text look new on both sides.
          const noteWithSentBodyAsBaseline = { ...updated, body: bodyAsStoredOnDisk(nextBody) };
          noteRef.current = noteWithSentBodyAsBaseline;
          setNote(noteWithSentBodyAsBaseline);
          refreshCategoriesIfNoteNamesNewOne(updated);
          lastSaveErrorRef.current = null;
          bumpNoteSaved(noteId);
          return true;
        }
        noteRef.current = updated;
        setNote(updated);
        if (backendMergedBody) {
          setBody(updated.body);
          applyRawText(updated.body, 'note_body');
          applyCurrentBody(updated.body);
          setReloadKey((key) => key + 1);
          setMode('read');
          setCommentaryOpen(true);
          api.listCommentary(noteId).then((items) => setCommentaryCount(items.length)).catch(() => {});
        }
        refreshCategoriesIfNoteNamesNewOne(updated);
      }
      lastSaveErrorRef.current = null;
      bumpNoteSaved(noteId);
      return true;
    } catch (e) {
      // Nothing was written; the draft stays dirty until the user reloads or overwrites.
      if (e instanceof StaleTableDataError) setStaleTableConflict(e);
      const message = noteAtSnapshot.pin_locked && isPinRequiredError(e)
        ? PIN_RELOCKED_UNSAVED_MESSAGE
        : e instanceof StaleTableDataError ? e.message : String(e);
      lastSaveErrorRef.current = message;
      setError(message);
      return false;
    } finally {
      setSaving(false);
    }
  }, [noteId, applyCurrentBody, applyRawText, readLatestBodyMarkdown, bumpNoteSaved,
    snapshotCellsForSave, recordCellsSaved, setStaleTableConflict]);

  const markNoteClean = useCallback(() => {
    setDirty(false);
    dirtyRef.current = false;
    editRevisionAtLastCleanRef.current = editRevisionRef.current;
  }, []);
  const readEditRevision = useCallback(() => editRevisionRef.current, []);
  const reportUnexpectedSaveError = useCallback((unexpectedError: unknown) => {
    const message = `Save failed: ${String(unexpectedError)}`;
    lastSaveErrorRef.current = message;
    setError(message);
    setSaving(false);
  }, []);
  // Stable for the component's lifetime; resolves true once the latest content is on disk.
  const { save } = useSerializedSave({
    persistLatestContent: persistLatestNoteContent,
    readEditRevision,
    markClean: markNoteClean,
    reportUnexpectedError: reportUnexpectedSaveError,
  });
  const saveRef = useRef(save);
  saveRef.current = save;
  // Save button and Cmd/Ctrl+S. With no content or metadata edits there is nothing to write, and
  // re-serializing the body could still change bytes on disk the user never touched.
  const saveExplicitly = useCallback(async (): Promise<boolean> => {
    const hasUnsavedEdits = dirtyRef.current || editRevisionRef.current !== editRevisionAtLastCleanRef.current;
    return hasUnsavedEdits ? save() : true;
  }, [save]);

  const saveBeforeSwitch = useCallback(async () => {
    if (!(await saveExplicitly())) return false;
    if (editRevisionRef.current === editRevisionAtLastCleanRef.current) return true;
    setError('New changes are still waiting to save. Wait for the save to finish, then switch books.');
    return false;
  }, [saveExplicitly]);
  // The next open replaces the backend's active book, so an unmount save is too late here.
  useImperativeHandle(bookSwitchRef, () => ({ saveBeforeSwitch }), [saveBeforeSwitch]);

  useEffect(() => {
    if (!dirty) return;
    const timer = setTimeout(() => { void saveRef.current(); }, 1500);
    return () => clearTimeout(timer);
  }, [revision, dirty]);

  useEffect(() => {
    const flush = () => { if (dirtyRef.current) void saveRef.current(); };
    const onVisibility = () => { if (document.hidden) flush(); };
    window.addEventListener('blur', flush);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      window.removeEventListener('blur', flush);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, []);

  // Synchronous copy of what the user typed, kept in case the unmount flush fails.
  const captureUnsavedEditRecovery = useCallback((): Omit<UnsavedEditRecovery, 'failureMessage'> => {
    const noteType = noteTypeRef.current;
    const editingSourceText = modeRef.current === 'source';
    let recoveredBody: string | null = null;
    if (noteType === 'table') {
      recoveredBody = editingSourceText ? rawTextRef.current : rowsToCsv(readLatestRows());
    } else if (noteType !== 'drawing' && !isLockedRef.current) {
      // Lifecycle-locked bodies are already kept as a local draft.
      recoveredBody = editingSourceText ? rawTextRef.current : currentBodyRef.current;
    }
    return {
      noteId,
      title: titleRef.current,
      summary: summaryTextRef.current,
      body: recoveredBody,
      isTableCsv: noteType === 'table',
    };
  }, [noteId, readLatestRows]);

  // Flush a pending save when the editor unmounts (e.g. switching to Settings or another view
  // mid-edit, which clears the autosave debounce). Without this, up to 1.5s of edits could be lost.
  // If that save fails, the typed text goes to the recovery store, since this editor is gone.
  // noteEditingFinished runs only after that save settles: it expedites the note's embed, which
  // would otherwise read the previous version, and the newer save would then wait the full debounce.
  useEffect(() => () => {
    flushPendingBody();
    if (bodyComputeTimerRef.current) clearTimeout(bodyComputeTimerRef.current);
    const finishEditing = () => { void api.noteEditingFinished(noteId).catch(() => {}); };
    if (!dirtyRef.current) {
      finishEditing();
      return;
    }
    const recovery = captureUnsavedEditRecovery();
    void saveRef.current().then((saved) => {
      if (!saved) {
        recordFailedFinalSave({ ...recovery, failureMessage: lastSaveErrorRef.current ?? 'the save failed' });
      }
      finishEditing();
    });
  }, [captureUnsavedEditRecovery, flushPendingBody, noteId, recordFailedFinalSave]);

  // Gate for actions that leave or rewrite the note: true when nothing is unsaved or the save
  // landed. Callers must abort on false so the user's unsaved text stays in the editor.
  const persistBeforeLeaving = useCallback(async (): Promise<boolean> => {
    if (!dirtyRef.current) return true;
    return saveRef.current();
  }, []);

  // Lock/PIN toggles and commentary Apply rewrite the stored note on the server. Unsaved text
  // must reach disk first: Apply would replace it, and once a note is locked the editor's
  // autosave sends the stored body, so text typed before the lock would never be written.
  const saveBeforeServerRewrite = useCallback(async (): Promise<boolean> => {
    flushPendingBody();
    return persistBeforeLeaving();
  }, [flushPendingBody, persistBeforeLeaving]);

  // The note changed on disk behind the editor: an AI job auto-applied its result
  // (NOTE_UPDATED_EVENT) or something bumped noteReloadSignal. A clean editor just reloads; with
  // unsaved text, reloading would drop it and autosaving would write the stale text over the
  // change, so saves pause until the user picks a side (see the banner).
  const reloadFromDisk = useCallback(async () => {
    const editRevisionBeforeReload = editRevisionRef.current;
    try {
      const reloaded = await loadNoteIntoEditor(
        modeRef.current,
        () => editRevisionRef.current === editRevisionBeforeReload,
      );
      if (!reloaded) {
        setNoteChangedElsewhereWhileDirty(true);
        return;
      }
      setReloadKey((key) => key + 1);
      markNoteClean();
    } catch (reloadError) {
      setError(String(reloadError));
    }
  }, [loadNoteIntoEditor, markNoteClean, setNoteChangedElsewhereWhileDirty]);

  const handleNoteChangedElsewhere = useCallback(() => {
    flushPendingBody();
    if (dirtyRef.current || editRevisionRef.current !== editRevisionAtLastCleanRef.current) {
      setNoteChangedElsewhereWhileDirty(true);
      return;
    }
    void reloadFromDisk();
  }, [flushPendingBody, reloadFromDisk, setNoteChangedElsewhereWhileDirty]);

  const reloadSignalSeenRef = useRef(noteReloadSignal);
  useEffect(() => {
    if (noteReloadSignal === reloadSignalSeenRef.current) return;
    reloadSignalSeenRef.current = noteReloadSignal;
    handleNoteChangedElsewhere();
  }, [handleNoteChangedElsewhere, noteReloadSignal]);

  const handleNoteChangedElsewhereRef = useRef(handleNoteChangedElsewhere);
  handleNoteChangedElsewhereRef.current = handleNoteChangedElsewhere;
  useEffect(() => {
    let stopListening: (() => void) | null = null;
    let unmounted = false;
    listen<NoteUpdatedPayload>(NOTE_UPDATED_EVENT, (event) => {
      if (event.payload.note_id !== noteId) return;
      // This editor's own placement: its new `prior` is already applied, nothing changed outside.
      if (consumeOwnNoteUpdate(noteId)) return;
      handleNoteChangedElsewhereRef.current();
    })
      .then((unlisten) => { if (unmounted) unlisten(); else stopListening = unlisten; })
      // No Tauri runtime (tests, plain browser): there are no backend jobs to hear from.
      .catch(() => {});
    return () => {
      unmounted = true;
      stopListening?.();
    };
  }, [noteId]);

  // Another program changed this note's file: same handling as an applied AI result (a clean
  // editor reloads, a dirty one pauses saves and asks). A book-wide change (categories, config,
  // or a rescan) names no notes, so the stored note is compared with the editor's baseline first
  // and only a real difference pauses saves; otherwise autosave carries on untouched.
  useNotesChangedExternally((change) => {
    if (change.note_ids.includes(noteId)) {
      handleNoteChangedElsewhereRef.current();
      return;
    }
    if (!change.book_wide) return;
    const baselineAtEvent = noteRef.current;
    api.getNote(noteId).then((onDisk) => {
      // A relocked note reads back blanked; the PIN relock path owns that case.
      if (onDisk.pin_locked && !onDisk.unlocked) return;
      if (storedNoteDiffersFromBaselines(onDisk, [baselineAtEvent, noteRef.current])) {
        handleNoteChangedElsewhereRef.current();
      }
    }).catch(() => {});
  });

  // "Keep my version": saves resume; core merges the body against the old baseline.
  const keepEditorVersionAfterOutsideChange = useCallback(() => {
    setNoteChangedElsewhereWhileDirty(false);
    setError(null);
    void saveRef.current();
  }, [setNoteChangedElsewhereWhileDirty]);

  // "Load the new version": the typed body is stored as a proposal first, so it is never lost.
  // Proposals only target the body, so edited title/summary text is kept in a comment beside it.
  const loadOutsideVersionKeepingMineAsProposal = useCallback(async () => {
    const typedBody = modeRef.current === 'source' ? rawTextRef.current : readLatestBodyMarkdown();
    const noteBeforeOutsideChange = noteRef.current;
    const typedTitle = titleRef.current;
    const typedSummary = summaryTextRef.current;
    const editedFieldLines = [
      typedTitle !== noteBeforeOutsideChange?.title ? `Title: ${typedTitle}` : null,
      typedSummary !== noteBeforeOutsideChange?.summary ? `Summary: ${typedSummary}` : null,
    ].filter((line): line is string => line !== null);
    try {
      await api.createCommentary(noteId, 'proposal', typedBody);
      if (editedFieldLines.length > 0) {
        await api.createCommentary(
          noteId,
          'comment',
          ['Unsaved edits kept when the note was reloaded:', ...editedFieldLines].join('\n'),
        );
      }
    } catch (proposalError) {
      setError(`Could not keep your text as a proposal, so the note was not reloaded: ${String(proposalError)}`);
      return;
    }
    setNoteChangedElsewhereWhileDirty(false);
    setError(null);
    api.listCommentary(noteId).then((items) => setCommentaryCount(items.length)).catch(() => {});
    await reloadFromDisk();
  }, [noteId, readLatestBodyMarkdown, reloadFromDisk, setNoteChangedElsewhereWhileDirty]);

  // PIN session relock (idle timeout or a lock from elsewhere) while this note shows decrypted
  // text: clean notes drop the plaintext at once. Dirty ones cannot be saved any more (the key is
  // gone), so their text stays on screen with a prompt to unlock and save rather than be lost.
  const pinSessionWasUnlockedRef = useRef(pinLockUnlocked);
  useEffect(() => {
    const sessionWasUnlocked = pinSessionWasUnlockedRef.current;
    pinSessionWasUnlockedRef.current = pinLockUnlocked;
    const shownNote = noteRef.current;
    if (!shownNote?.pin_locked || !shownNote.unlocked) return;
    if (pinLockUnlocked) {
      if (pinRelockedWithUnsavedEdits) {
        setPinRelockedWithUnsavedEdits(false);
        setError(null);
        void saveRef.current();
      }
      return;
    }
    if (!sessionWasUnlocked) return;
    setAiToolsOpen(false);
    flushPendingBody();
    if (dirtyRef.current) {
      setPinRelockedWithUnsavedEdits(true);
      setError(PIN_RELOCKED_UNSAVED_MESSAGE);
      return;
    }
    pendingEditorStateRef.current = null;
    setNote({ ...shownNote, unlocked: false, summary: '', body: '' });
    setSummary('');
    setBody('');
    applyRawText('', 'note_body');
    applyCurrentBody('');
    setEditModeSearchText('');
    setReloadKey((key) => key + 1);
  }, [applyCurrentBody, applyRawText, flushPendingBody, pinLockUnlocked, pinRelockedWithUnsavedEdits]);

  const requestPinUnlock = usePinLockStore((state) => state.requestUnlock);

  const restoreUnsavedEditRecovery = useCallback(() => {
    const shownNote = noteRef.current;
    if (!pendingRecovery || (shownNote?.pin_locked && !shownNote.unlocked)) return;
    setTitle(pendingRecovery.title);
    setSummary(pendingRecovery.summary);
    if (pendingRecovery.body !== null) {
      applyRawText(pendingRecovery.body, 'user_typed');
      if (pendingRecovery.isTableCsv) {
        // The CSV is checked by the strict parser when it is saved or the mode is switched.
        markCellsEdited();
        setMode('source');
      } else {
        setBody(pendingRecovery.body);
        applyCurrentBody(pendingRecovery.body);
        setReloadKey((key) => key + 1);
      }
    }
    discardRecovery(noteId);
    markDirty();
  }, [applyCurrentBody, applyRawText, discardRecovery, markCellsEdited, markDirty, noteId, pendingRecovery]);

  // noteEditingFinished is left to the unmount cleanup, which runs it once the final save settles;
  // calling it here too made Back wait on a second backend round trip.
  const persistBeforeBack = useCallback(async () => {
    // New keystrokes can arrive during an in-flight save while repeated Back presses are coalesced.
    do {
      if (!(await saveExplicitly())) return false;
    } while (editRevisionRef.current !== editRevisionAtLastCleanRef.current);
    return true;
  }, [saveExplicitly]);

  const { handleBack, registerMenuDismissal } = useNoteBackNavigation(persistBeforeBack, closeEditor, () => {
    if (findOpen) {
      setFindOpen(false);
    } else if (detailsOpen && !editorFocusMode) {
      setDetailsOpen(false);
    } else {
      return false;
    }
    focusMoreButton();
    return true;
  });

  // Prev/Next switch notes; flush this note first so its edits land under its own id.
  const openNeighborNote = useCallback(async (neighborNoteId: string) => {
    if (!(await persistBeforeLeaving())) return;
    openEditor(neighborNoteId, 'read');
  }, [openEditor, persistBeforeLeaving]);

  const handleDelete = useCallback(async () => {
    if (!note) return;
    const isImageObject = note.type === 'picture' || note.type === 'drawing';
    const message = isImageObject
      ? 'Delete this image object and its tracked asset now? This cannot be undone.'
      : 'Move this note to trash? It will be permanently removed after the configured deletion delay.';
    if (!(await requestConfirmation({ message, confirmLabel: isImageObject ? 'Delete' : 'Move to trash', destructive: true }))) return;
    try {
      if (isImageObject) {
        await api.deleteImageObjectNow(noteId);
      } else {
        await api.requestDeletion(noteId);
      }
      noteStructureMayHaveChanged();
      closeEditor();
    } catch (e) {
      setError(String(e));
    }
  }, [note, noteId, closeEditor]);

  const switchMode = useCallback((nextMode: NoteScreenMode) => {
    if (nextMode === mode) return;
    // Same stale-closure hazard as save(): the flushed markdown must come from the ref, otherwise
    // switching out of edit mode discards the keystrokes typed since the last coalesce.
    const latestBodyMarkdown = readLatestBodyMarkdown();
    if (mode === 'source') {
      if (noteTypeRef.current === 'table') {
        if (!tableLoadFailedRef.current) {
          // The grid shows what will be saved, so malformed CSV keeps the user in source mode.
          const parsedCsv = sourceTextCanBecomeTableRows(rawTextOriginRef.current)
            ? parseCsvForSave(rawTextRef.current)
            : { ok: false as const, error: TABLE_SOURCE_TEXT_NOT_FROM_CSV_MESSAGE };
          if (!parsedCsv.ok) {
            setError(parsedCsv.error);
            return;
          }
          showRows(parsedCsv.rows);
        }
      } else {
        const text = rawTextRef.current;
        setBody(text);
        applyCurrentBody(text);
        setReloadKey((k) => k + 1);
      }
    } else if (nextMode === 'source') {
      if (noteTypeRef.current === 'table') {
        applyRawText(rowsToCsv(readLatestRows()), 'table_csv');
      } else {
        applyRawText(latestBodyMarkdown, 'note_body');
      }
    } else if (mode === 'edit') {
      setBody(latestBodyMarkdown);
    }
    setMode(nextMode);
  }, [applyCurrentBody, applyRawText, mode, readLatestBodyMarkdown, readLatestRows, showRows]);

  // Table grid edits (only used when note.type === 'table').
  const updateTableRows = useCallback((transform: (previousRows: string[][]) => string[][]) => {
    if (tableLoadFailedRef.current) return;
    editRows(transform);
    markDirty();
  }, [editRows, markDirty]);

  // Stale-CSV conflict choices. Both are explicit user actions; until one is taken the draft
  // stays on screen and unsaved.
  const reloadTableCellsFromDisk = useCallback(async () => {
    try {
      showTableCellsFromDisk(await api.readTableData(noteId));
      setError(null);
      // Title/summary edits may still be unsaved; the cells are clean, so this save skips the CSV.
      void saveRef.current();
    } catch (reloadError) {
      setError(String(reloadError));
    }
  }, [noteId, showTableCellsFromDisk]);
  const overwriteTableWithMyVersion = useCallback(() => {
    acceptChangedFileForOverwrite();
    void saveRef.current();
  }, [acceptChangedFileForOverwrite]);

  const unwrapWholeNoteFence = useCallback(() => {
    const detected = detectAccidentalWholeNoteCodeFence(
      modeRef.current === 'source' ? rawTextRef.current : body,
    );
    if (!detected) return;
    setBody(detected.innerMarkdown);
    applyRawText(detected.innerMarkdown, 'note_body');
    applyCurrentBody(detected.innerMarkdown);
    markDirty();
  }, [applyCurrentBody, applyRawText, body, markDirty]);

  const bodyForRead = useMemo(
    () => mode === 'source' ? rawText : mode === 'read' ? body : currentBody,
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [mode, rawText, revision, body, currentBody],
  );

  const accidentalWholeNoteFence = useMemo(
    () => (mode === 'read' || mode === 'source')
      ? detectAccidentalWholeNoteCodeFence(bodyForRead)
      : null,
    [bodyForRead, mode],
  );

  useEffect(() => {
    if (mode === 'read' || isImageObjectType(noteTypeRef.current)) {
      setCharCount(null);
      return;
    }
    const text = mode === 'source' ? rawText : currentBody;
    setCharCount(text.length);
  }, [mode, rawText, revision, currentBody]);

  const findSearchText = useMemo(() => {
    if (mode === 'source') return rawText;
    if (mode === 'edit') return editModeSearchText;
    return bodyForRead;
  }, [bodyForRead, editModeSearchText, mode, rawText]);

  const findMatches = useMemo(
    () => findLiteralMatches(findSearchText, findPattern),
    [findPattern, findSearchText],
  );
  const findMatchCount = findMatches.length;
  const activeFindMatch = findMatches[findIndex] ?? null;

  const moveFind = useCallback((direction: 1 | -1) => {
    if (findMatchCount === 0) return;
    setFindIndex((current) => {
      const next = findHasNavigated
        ? (current + direction + findMatchCount) % findMatchCount
        : direction === 1 ? 0 : findMatchCount - 1;
      return next;
    });
    setFindHasNavigated(true);
    setFindNavigationRequest((request) => request + 1);
  }, [findHasNavigated, findMatchCount]);

  useEffect(() => {
    setFindIndex(0);
    setFindHasNavigated(false);
  }, [findPattern, mode, noteId]);

  useEffect(() => {
    setFindIndex((current) => clampFindIndex(current, findMatchCount));
  }, [findMatchCount]);

  useEffect(() => {
    if (mode !== 'source' || !activeFindMatch || !findHasNavigated) return;
    requestAnimationFrame(() => {
      const el = rawTextareaRef.current;
      if (!el) return;
      el.focus();
      el.setSelectionRange(activeFindMatch.start, activeFindMatch.end);
      centerTextareaSelection(el, rawTextRef.current, activeFindMatch.start);
    });
  }, [activeFindMatch, findHasNavigated, findNavigationRequest, mode]);

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'f') {
        event.preventDefault();
        setFindOpen(true);
      }
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, []);

  // Split resolves to the error text SplitDialog shows, or null on success.
  const handleMergeCommitted = useCallback((result: MergeNotesResult) => {
    const updated = result.note;
    lastPersistedNoteRef.current = updated;
    setNote(updated);
    setTitle(updated.title);
    setSummary(updated.summary);
    setBody(updated.body);
    applyCurrentBody(updated.body);
    setReloadKey((key) => key + 1);
    markNoteClean();
    setMode('read');
    // Merged sources leave the book order.
    noteStructureMayHaveChanged();
    api.allCategories().then(setCategories).catch(() => {});
  }, [applyCurrentBody, markNoteClean, setCategories]);

  const { openMergePicker, mergeDialogs } = useMergeFlow({
    note,
    persistBeforeLeaving,
    unsavedTextBlockedMessage: UNSAVED_TEXT_BLOCKED_ACTION_MESSAGE,
    onMerged: handleMergeCommitted,
  });

  // `splitAtUtf8Byte` arrives already converted from the editor's UTF-16 index (SplitDialog).
  const handleSplit = useCallback(async (splitAtUtf8Byte: number, secondTitle?: string): Promise<string | null> => {
    if (!note || note.type === 'table' || note.type === 'picture' || note.type === 'drawing') return null;
    flushPendingBody();
    if (!Number.isFinite(splitAtUtf8Byte) || splitAtUtf8Byte < 0) return 'Split offset must be a non-negative number.';
    // The split offset was computed from the editor text; splitting an older on-disk body would
    // cut at the wrong place.
    if (!(await persistBeforeLeaving())) return UNSAVED_TEXT_BLOCKED_ACTION_MESSAGE;
    try {
      const result = await api.splitNote({ note_id: note.id, split_at: splitAtUtf8Byte, second_title: secondTitle || null });
      setNote(result.first);
      setTitle(result.first.title);
      setSummary(result.first.summary);
      setBody(result.first.body);
      applyCurrentBody(result.first.body);
      setReloadKey((key) => key + 1);
      markNoteClean();
      setMode('read');
      setSplitPlacementWarnings(result.placement_warnings ?? []);
      // The second half is placed after the first, so the cached order (and Next) is stale.
      noteStructureMayHaveChanged();
      return null;
    } catch (splitError) {
      // Core may have changed the note before failing; show what is on disk now so neither a
      // retry nor an autosave works from the pre-split text.
      await reloadFromDisk();
      return String(splitError);
    }
  }, [applyCurrentBody, flushPendingBody, markNoteClean, note, persistBeforeLeaving, reloadFromDisk]);

  const handleFork = useCallback(async () => {
    if (!note || forking) return;
    if (!(await persistBeforeLeaving())) return;
    setForking(true);
    setError(null);
    try {
      const forked = await api.forkNote(note.id);
      noteStructureMayHaveChanged();
      openEditor(forked.id, 'edit');
    } catch (error) {
      setError(String(error));
    } finally {
      setForking(false);
    }
  }, [forking, note, openEditor, persistBeforeLeaving]);

  // Apply/Replace rewrites the stored body. A lifecycle-locked note's draft lives only in this
  // editor (and a localStorage key tied to the current body), so it must be submitted or
  // discarded first rather than silently orphaned.
  const prepareForCommentaryApply = useCallback(async (): Promise<string | null> => {
    if (proposalDraftDirty) return 'Submit or discard your draft before applying a proposal.';
    return (await saveBeforeServerRewrite()) ? null : UNSAVED_TEXT_BLOCKED_ACTION_MESSAGE;
  }, [proposalDraftDirty, saveBeforeServerRewrite]);

  // Lock/PIN changes come back already persisted, so they replace the note without marking it
  // dirty; the editor's own text was saved just before (saveBeforeServerRewrite).
  const handlePersistedMetaChange = useCallback((updated: NoteDto) => {
    if (lastPersistedNoteRef.current) recordSavedNoteInBookOrder(lastPersistedNoteRef.current, updated);
    lastPersistedNoteRef.current = updated;
    setNote(updated);
  }, []);
  const handlePersistedPlacement = useCallback((placement: PersistedPlacement) => {
    setNote((current) => (current ? applyPersistedPlacement(current, placement) : current));
    if (lastPersistedNoteRef.current) {
      lastPersistedNoteRef.current = applyPersistedPlacement(lastPersistedNoteRef.current, placement);
    }
    noteStructureMayHaveChanged();
  }, []);

  const handleCommentaryApplied = useCallback((updated: NoteDto) => {
    // Applying commentary can add categories to the note, which can move it in the book.
    noteStructureMayHaveChanged();
    lastPersistedNoteRef.current = updated;
    setNote(updated);
    setTitle(updated.title);
    setSummary(updated.summary);
    setBody(updated.body);
    applyCurrentBody(updated.body);
    setReloadKey((key) => key + 1);
    markNoteClean();
    setProposalDraftDirty(false);
    setMode('read');
    api.listCommentary(updated.id).then((items) => setCommentaryCount(items.length)).catch(() => {});
  }, [applyCurrentBody, markNoteClean]);

  const discardDraft = useCallback(() => {
    if (!note) return;
    removeLockedDraft(note);
    setBody(note.body);
    applyCurrentBody(note.body);
    setReloadKey((k) => k + 1);
    setProposalDraftDirty(false);
    if (note.type !== 'table') {
      applyRawText(note.body, 'note_body');
      return;
    }
    // A table's draft is CSV and its note body is empty: go back to the file on disk. If it cannot
    // be read the grid holds neither the file nor a kept draft, so it turns read-only.
    api.readTableData(noteId)
      .then(showTableCellsFromDisk)
      .catch((loadError) => showTableCellsLoadFailure(String(loadError)));
  }, [applyCurrentBody, applyRawText, note, noteId, showTableCellsFromDisk, showTableCellsLoadFailure]);

  const submitProposal = useCallback(async () => {
    if (!note) return;
    // A proposal on a locked note is the only record of the user's draft, so it must carry the
    // post-flush markdown rather than the closure's pre-flush copy.
    const draftBody = readLatestBodyMarkdown();
    setSubmittingProposal(true);
    setError(null);
    try {
      const commentary = await api.createCommentary(noteId, 'proposal', draftBody);
      // Same rule as a manual AI run: a PIN-locked note is only sent while the user has it unlocked.
      const noteReadableByAi = !note.pin_locked || !!note.unlocked;
      if (note.metadata.lifecycle?.lock === 'fact_check_gate' && noteReadableByAi) {
        void api.enqueueLlmJob({
          target_note_id: noteId,
          task: 'fact_check',
          for_proposal_id: commentary.id,
        });
        notifyLlmJobSubmitted();
      }
      discardDraft();
      setCommentaryOpen(true);
      api.listCommentary(noteId).then((items) => setCommentaryCount(items.length)).catch(() => {});
    } catch (e) {
      setError(String(e));
    } finally {
      setSubmittingProposal(false);
    }
  }, [note, noteId, discardDraft, notifyLlmJobSubmitted, readLatestBodyMarkdown]);

  const toggleEditorFocusMode = useCallback(() => {
    const enteringFocusMode = !editorFocusMode;
    setEditorFocusMode(enteringFocusMode);
    setSidebarOpen(false);
    if (enteringFocusMode) setRelatedNotesCollapsed(true);
  }, [editorFocusMode, setEditorFocusMode, setSidebarOpen]);

  // Focus hides the desktop sidebar only while the editor is on screen: Focus persists across
  // launches and the collapse flag is global, so collapse on open and give the sidebar back when
  // the editor closes (or Focus ends), or every other view would inherit a hidden sidebar. The
  // sidebar goes back to how the user left it, not to "expanded". The phone drawer is already
  // closed whenever a note opens, and its toggle must keep working.
  useEffect(() => {
    if (!editorFocusMode) return;
    const sidebarCollapsedBeforeFocus = useStore.getState().desktopSidebarCollapsed;
    setDesktopSidebarCollapsed(true);
    return () => setDesktopSidebarCollapsed(sidebarCollapsedBeforeFocus);
  }, [editorFocusMode, setDesktopSidebarCollapsed]);

  // ── Render ──────────────────────────────────────────────────────────────────

  if (!note) {
    return (
      <div className="editor-loading">
        {error ? <span className="editor-error">{error}</span> : 'Loading…'}
      </div>
    );
  }

  const isTable = note.type === 'table';
  const isImageObject = note.type === 'picture' || note.type === 'drawing';
  const isLocked = hasLifecycleLock(note);
  const isPinLockedAndHidden = !!note.pin_locked && !note.unlocked;
  const titleField = (
    <input
      className="editor-title"
      aria-label="Note title"
      value={title}
      readOnly={mode === 'read'}
      onChange={(event) => {
        const nextTitle = event.target.value;
        titleRef.current = nextTitle;
        setTitle(nextTitle);
        markDirty();
      }}
      placeholder="Note title…"
    />
  );

  const editorConfig: InitialConfigType = {
    namespace: `note-${noteId}`,
    nodes: [CategoryNode, ClozeNode, PluginBlockNode, PipeTableNode, HeadingNode, QuoteNode, ListNode, ListItemNode, CodeNode, CodeHighlightNode, LinkNode],
    onError: (err) => setError(err.message),
    theme: {
      root: 'lexical-root',
      paragraph: 'lexical-paragraph',
      // Element styling comes from `.prose` on the contentEditable; these classes are hooks only.
      heading: { h1: 'lexical-h1', h2: 'lexical-h2', h3: 'lexical-h3', h4: 'lexical-h4' },
      quote: 'lexical-quote',
      code: 'prose-code-block',
      list: {
        ul: 'lexical-list-ul', ol: 'lexical-list-ol', listitem: 'lexical-listitem',
        // Lexical nests a list inside an extra <li>; without this class that wrapper shows a stray marker.
        nested: { listitem: 'lexical-nested-listitem' },
      },
      text: { bold: 'lexical-bold', italic: 'lexical-italic', underline: 'lexical-underline', code: 'lexical-code-inline', strikethrough: 'lexical-strikethrough' },
    },
  };

  return (
    <div
      ref={observeEditorWidth}
      className={`editor-container selectable${compact ? ' editor-container--compact' : ''}${editorFocusMode ? ' editor-container--focus' : ''}`}
    >
      <EditorHeader
        key={compact ? 'compact' : 'wide'}
        compact={compact}
        compactTitle={compact ? titleField : undefined}
        compactDetails={compact ? {
          id: detailsId,
          open: detailsOpen,
          onToggle: () => {
            setDetailsOpen(!detailsOpen);
            if (!detailsOpen) requestAnimationFrame(() => detailsRef.current?.focus());
          },
        } : undefined}
        registerMenuDismissal={registerMenuDismissal}
        moreButtonRef={moreButtonRef}
        onBack={handleBack}
        hasPrevious={!!neighbors.previous}
        previousTitle={neighbors.previous ? `Previous: ${displayNeighbor(neighbors.previous)}` : 'No previous sorted note'}
        onPrevious={() => neighbors.previous && void openNeighborNote(neighbors.previous.id)}
        hasNext={!!neighbors.next}
        nextTitle={neighbors.next ? `Next: ${displayNeighbor(neighbors.next)}` : 'No next sorted note'}
        onNext={() => neighbors.next && void openNeighborNote(neighbors.next.id)}
        mode={mode}
        modeDisabled={isImageObject}
        onModeChange={switchMode}
        onFind={() => setFindOpen((open) => !open)}
        onCommentary={() => {
          setCommentaryOpen((open) => !open);
          clearCommentaryFocus();
        }}
        commentaryCount={commentaryCount}
        focusMode={editorFocusMode}
        onFocus={toggleEditorFocusMode}
        dirty={dirty}
        saving={saving}
        onSave={saveExplicitly}
        mergeDisabled={note.pin_locked || isLocked}
        mergeTitle={note.pin_locked
          ? 'PIN-locked notes cannot be merged'
          : isLocked ? 'Locked notes cannot be merged' : 'Merge another note into this note'}
        onMerge={openMergePicker}
        forkDisabled={!!note.pin_locked}
        forkTitle={note.pin_locked ? 'PIN-locked notes cannot be forked' : 'Duplicate this note'}
        forking={forking}
        onFork={handleFork}
        splitDisabled={isTable || isImageObject || note.pin_locked || isLocked}
        splitTitle={note.pin_locked
          ? 'PIN-locked notes cannot be split'
          : isLocked ? 'Locked notes cannot be split' : 'Split this note at an offset'}
        onSplit={() => {
          flushPendingBody();
          setSplitDialogOpen(true);
        }}
        aiToolsDisabledReason={isPinLockedAndHidden || pinRelockedWithUnsavedEdits
          ? 'Unlock this PIN-locked note to run AI tools on it'
          : undefined}
        onAiTools={() => setAiToolsOpen(true)}
        onDelete={handleDelete}
      />
      <div className="editor-content">
        {compact && mode === 'edit' && !isImageObject && !isPinLockedAndHidden && (
          <div className="editor-compact-tools" ref={setCompactToolsHost} />
        )}
        <EditorHeading
          compact={compact}
          detailsId={detailsId}
          detailsOpen={detailsOpen}
          detailsRef={detailsRef}
          onToggleDetails={() => setDetailsOpen((open) => !open)}
          note={note}
          title={title}
          titleField={titleField}
          summary={summary}
          readOnly={mode === 'read'}
          summaryHidden={isPinLockedAndHidden}
          activity={noteActivity}
          charCount={!isTable || mode === 'source' ? charCount : null}
          onSummaryChange={(value) => {
            setSummary(value);
            markDirty();
          }}
          onCategoryClick={(category) => {
            setActiveCategory(category);
            setView('category');
          }}
        >
          {(detailsOpen) => (
            <MetaPanel
              embeddedOpen={detailsOpen}
              note={note}
              categories={pickerCategories}
              noteTitles={noteTitles}
              requestNoteTitles={requestNoteTitles}
              onChange={handleMetaChange}
              onPersistedChange={handlePersistedMetaChange}
              onPersistedPlacement={handlePersistedPlacement}
              saveBeforeLockChange={saveBeforeServerRewrite}
            />
          )}
        </EditorHeading>

        {findOpen && (
          <FindBar
            pattern={findPattern}
            matchCount={findMatchCount}
            matchIndex={findIndex}
            onPatternChange={setFindPattern}
            onNext={() => moveFind(1)}
            onPrevious={() => moveFind(-1)}
            onClose={() => setFindOpen(false)}
          />
        )}

        {error && (
          <div className="editor-error-banner" role="alert">
            {error}
            {pinRelockedWithUnsavedEdits && (
              <button type="button" className="btn btn--sm editor-banner-action" onClick={() => void requestPinUnlock()}>
                Unlock to save
              </button>
            )}
          </div>
        )}
        {splitPlacementWarnings.length > 0 && (
          <div className="editor-error-banner" role="status">
            <span>The note was split. {splitPlacementWarnings.join(' ')}</span>
            <button type="button" className="btn btn--sm editor-banner-action" onClick={() => setSplitPlacementWarnings([])}>
              Dismiss
            </button>
          </div>
        )}
        {noteChangedElsewhereWhileDirty && (
          <div className="editor-repair-banner" role="alert">
            <span>
              This note was changed outside the editor (for example, an AI result was applied) while you
              had unsaved changes. Your text is kept here; saving is paused until you choose.
            </span>
            <button type="button" className="btn btn--sm" onClick={keepEditorVersionAfterOutsideChange}>Keep my version</button>
            {!isTable && !isImageObject && (
              <button type="button" className="btn btn--sm" onClick={() => void loadOutsideVersionKeepingMineAsProposal()}>
                Load new version (mine saved as a proposal)
              </button>
            )}
          </div>
        )}
        {isTable && staleTableConflict !== null && (
          <div className="editor-error-banner" role="alert">
            <span>
              The table changed on disk since it was loaded, so your cell edits were not saved.
            </span>
            <button type="button" onClick={() => void reloadTableCellsFromDisk()}>
              Reload table (discard my cell edits)
            </button>
            <button type="button" onClick={overwriteTableWithMyVersion}>Overwrite with my version</button>
          </div>
        )}
        {isTable && tableLoadError !== null && (
          <div className="editor-error-banner" role="alert">
            The table data could not be loaded ({tableLoadError}). It is read-only so the file on disk
            is not overwritten; reopen the note to try again.
          </div>
        )}
        {pendingRecovery && (
          <div className="editor-repair-banner" role="alert">
            <span>
              Your last changes to this note could not be saved ({pendingRecovery.failureMessage}).
              {pendingRecovery.body === null && ' Only the title and summary could be kept.'}
            </span>
            {isPinLockedAndHidden ? (
              // Restored text in a hidden note would be saved as an "unlocked: false" DTO, which
              // core answers by keeping the stored ciphertext: the restore would vanish.
              <button type="button" className="btn btn--sm" onClick={() => void requestPinUnlock()}>Unlock to restore</button>
            ) : (
              <button type="button" className="btn btn--sm" onClick={restoreUnsavedEditRecovery}>Restore unsaved changes</button>
            )}
            <button
              type="button"
              className="btn btn--sm"
              onClick={async () => {
                const confirmed = await requestConfirmation({
                  message: 'Discard the unsaved changes? This cannot be undone.',
                  confirmLabel: 'Discard',
                  destructive: true,
                });
                if (confirmed) discardRecovery(noteId);
              }}
            >
              Discard
            </button>
          </div>
        )}
        {/* ── Body / Data area ── */}
        {accidentalWholeNoteFence && !isTable && !isImageObject && (
          <div className="editor-repair-banner">
            <span>This note is stored as one fenced code block, so its markdown is shown as code.</span>
            <button type="button" className="btn btn--sm" onClick={unwrapWholeNoteFence}>
              Unwrap outer fence
            </button>
          </div>
        )}

        {isLocked && !isImageObject && (
          <div className={`editor-locked-banner${proposalDraftDirty ? ' editor-locked-banner--draft' : ''}`}>
            {proposalDraftDirty ? (
              <>
                <span>Draft changes won't be saved automatically on this locked note.</span>
                <div className="editor-locked-actions">
                  <button className="btn btn--primary btn--sm" onClick={() => void submitProposal()} disabled={submittingProposal}>
                    {submittingProposal ? 'Submitting…' : 'Submit proposal'}
                  </button>
                  <button className="btn btn--sm" onClick={discardDraft} disabled={submittingProposal}>
                    Discard draft
                  </button>
                </div>
              </>
            ) : (
              <span>This note is locked — edits will be staged as a proposal before applying.</span>
            )}
          </div>
        )}

        {!isTable && !isImageObject && !isPinLockedAndHidden && (
          <OverlapBanner noteId={noteId} savedBody={note.body} secondaryLoadQueue={secondaryLoadQueue} />
        )}

        {isPinLockedAndHidden ? (
          <PinLockedPlaceholder />
        ) : isImageObject ? (
          note.type === 'drawing' ? (
            <DrawingEditor
              note={note}
              markDirty={markDirty}
              getSvgRef={drawingSvgRef}
              onSaved={(updated) => {
                setNote(updated);
                setBody(updated.body);
                applyCurrentBody(updated.body);
              }}
            />
          ) : (
            <div className="editor-image-object">
              <div className="editor-image-preview">
                {imageData ? (
                  <img src={imageData} alt={title || note.asset?.original_filename || 'Imported image'} loading="lazy" decoding="async" />
                ) : (
                  <div className="editor-image-missing">Image asset is missing.</div>
                )}
              </div>
              {note.asset && (
                <div className="editor-image-facts">
                  {note.asset.media_type} · {note.asset.intrinsic_dimensions[0]} × {note.asset.intrinsic_dimensions[1]} · {note.asset.original_filename}
                </div>
              )}
              <textarea
                className="editor-image-description"
                value={body}
                onChange={(event) => {
                  const value = event.target.value;
                  setBody(value);
                  applyCurrentBody(value);
                  markDirty();
                }}
                placeholder="Caption, provenance, or description…"
              />
            </div>
          )
        ) : mode === 'read' ? (
          <div className="editor-read-wrap">
            <MarkdownRenderer
              markdown={bodyForRead}
              className="editor-read-body prose"
              findPattern={findPattern}
              findMatchIndex={findIndex}
              onRendered={reportBodyRendered}
            />
          </div>
        ) : isTable && mode !== 'source' ? (
          <TableGridEditor
            controlsHost={compact ? compactToolsHost : null}
            rows={rows}
            readOnly={tableLoadError !== null}
            updateRows={updateTableRows}
            onPasteError={setError}
          />
        ) : mode === 'source' ? (
          // Raw textarea (markdown for text notes, CSV for table notes)
          <div className="editor-body-wrap">
            <textarea
              ref={rawTextareaRef}
              className="editor-raw-textarea"
              aria-label={isTable ? "Table CSV source" : "Note source"}
              value={rawText}
              readOnly={isTable && tableLoadError !== null}
              onChange={(e) => {
                const value = e.target.value;
                applyRawText(value, 'user_typed');
                applyCurrentBody(value);
                if (isLocked && note) {
                  writeLockedDraft(note, value);
                  setProposalDraftDirty(true);
                } else {
                  if (isTable) markCellsEdited();
                  markDirty();
                }
              }}
              spellCheck={false}
            />
            <BodyStats count={charCount} visible={!compact} />
          </div>
        ) : !pluginsLoaded ? (
          // Hold until list_plugins() settles so InitBodyPlugin fires with the correct transformers.
          <div className="editor-body-wrap"><div className="editor-loading">Loading…</div></div>
        ) : (
          // Text note: Lexical rich text editor
          <LexicalComposer key={`${noteId}-${reloadKey}`} initialConfig={editorConfig}>
            <Toolbar compact={compact} compactHost={compactToolsHost} registerMenuDismissal={registerMenuDismissal} />
            <AutocompletePlugin categories={pickerCategories} notes={noteTitles} requestNotes={requestNoteTitles} />
            <div className="editor-body-wrap">
              <RichTextPlugin
                contentEditable={<ContentEditable className="lexical-content-editable prose" aria-label="Note body" />}
                placeholder={<div className="lexical-placeholder">Write the note body here…</div>}
                // A stable component: an inline one is a new type on every Editor render, which
                // remounts every decorator (a pipe-table grid lost focus and keystrokes on phones).
                ErrorBoundary={LexicalErrorBoundary}
              />
              <BodyStats count={charCount} visible={!compact} />
            </div>
            <HistoryPlugin />
            <ListPlugin />
            <MarkdownShortcutPlugin transformers={transformers} />
            {/* Selection-only updates (a click, arrow keys) are not edits and must not trigger a save. */}
            <OnChangePlugin ignoreSelectionChange onChange={handleEditorChange} />
            <InitBodyPlugin body={body} transformers={transformers} />
            <SaveShortcutPlugin onSave={saveExplicitly} />
            <LexicalFindPlugin
              activeMatch={activeFindMatch}
              enabled={findOpen && mode === 'edit' && findHasNavigated}
              navigationRequest={findNavigationRequest}
            />
          </LexicalComposer>
        )}

        {!commentaryOpen && (
          <RelatedCarousel
            noteId={noteId}
            secondaryLoadQueue={secondaryLoadQueue}
            collapsed={relatedNotesCollapsed}
            onCollapsedChange={setRelatedNotesCollapsed}
          />
        )}
      </div>

      {commentaryOpen && (
        <CommentaryPanel
          note={note}
          currentBody={bodyForRead}
          focusId={commentaryFocusId}
          onClose={() => {
            setCommentaryOpen(false);
            clearCommentaryFocus();
          }}
          onApplied={handleCommentaryApplied}
          prepareForApply={prepareForCommentaryApply}
          onCountChange={setCommentaryCount}
          unlockDelayHours={unlockDelayHours}
        />
      )}
      <LlmToolsMenu
        noteId={noteId}
        open={aiToolsOpen && !isPinLockedAndHidden && !pinRelockedWithUnsavedEdits}
        onClose={() => setAiToolsOpen(false)}
        returnFocus={focusMoreButton}
      />
      {mergeDialogs}
      {splitDialogOpen && (
        <SplitDialog
          body={currentBody}
          defaultOffset={mode === 'source' ? rawTextareaRef.current?.selectionStart ?? rawText.length : currentBody.length}
          onClose={() => setSplitDialogOpen(false)}
          onSplit={handleSplit}
        />
      )}
    </div>
  );
}
