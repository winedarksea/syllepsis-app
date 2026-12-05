// Unified note editor: handles all note types in one component.
// Text types use Lexical rich text or a raw markdown textarea.
// Table type uses an editable grid or a raw CSV textarea.
// The top toolbar, meta panel, LLM tools, and save logic are always shared.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { LexicalComposer, type InitialConfigType } from '@lexical/react/LexicalComposer';
import { RichTextPlugin } from '@lexical/react/LexicalRichTextPlugin';
import { ContentEditable } from '@lexical/react/LexicalContentEditable';
import { HistoryPlugin } from '@lexical/react/LexicalHistoryPlugin';
import { OnChangePlugin } from '@lexical/react/LexicalOnChangePlugin';
import { ListPlugin } from '@lexical/react/LexicalListPlugin';
import { MarkdownShortcutPlugin } from '@lexical/react/LexicalMarkdownShortcutPlugin';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { $convertFromMarkdownString, $convertToMarkdownString, TRANSFORMERS } from '@lexical/markdown';
import type { Transformer } from '@lexical/markdown';
import { HeadingNode, QuoteNode } from '@lexical/rich-text';
import { ListNode, ListItemNode } from '@lexical/list';
import { CodeNode, CodeHighlightNode } from '@lexical/code-core';
import { LinkNode } from '@lexical/link';
import { $createRangeSelection, $getRoot, $getSelection, $isRangeSelection, $setSelection } from 'lexical';
import type { EditorState, LexicalEditor } from 'lexical';
import { CategoryNode } from './nodes/CategoryNode';
import { ClozeNode } from './nodes/ClozeNode';
import { PluginBlockNode } from './nodes/PluginBlockNode';
import { createPluginCodeTransformer } from './pluginCodeTransformer';
import { Toolbar } from './Toolbar';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { Icon } from '../components/Icon';
import { MarkdownRenderer } from '../components/MarkdownRenderer';
import { detectAccidentalWholeNoteCodeFence } from '../lib/wholeNoteFence';
import { usePinLockStore } from '../lib/pinLock';
import type { Category, LookupEntry, NoteDto, NoteEmbeddingDetails, NoteNeighbors, NoteScreenMode, NoteSyncActivity } from '../types';
import { RelatedCarousel } from '../components/RelatedCarousel';
import { MetaPanel } from './MetaPanel';
import { LlmToolsMenu } from './LlmToolsMenu';
import { CommentaryPanel } from './CommentaryPanel';
import { DrawingEditor } from './DrawingEditor';
import { clampFindIndex, findLiteralMatches, type EditorFindMatch } from './find';
import { useSerializedSave } from './serializedSave';
import { parseCsvForSave } from './tableCsv';
import './Editor.css';

// ── CSV helpers for table raw mode ────────────────────────────────────────────

function rowsToCsv(rows: string[][]): string {
  return rows
    .map((row) =>
      row
        .map((cell) => {
          if (cell.includes(',') || cell.includes('"') || cell.includes('\n')) {
            return `"${cell.replace(/"/g, '""')}"`;
          }
          return cell;
        })
        .join(','),
    )
    .join('\n');
}

function csvToRows(text: string): string[][] {
  const lines = text.split(/\r?\n/);
  const parsed = lines.map((line) => {
    const cells: string[] = [];
    let cell = '';
    let inQuotes = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (ch === '"' && inQuotes) {
        if (line[i + 1] === '"') { cell += '"'; i++; }
        else { inQuotes = false; }
      } else if (ch === '"') {
        inQuotes = true;
      } else if (ch === ',' && !inQuotes) {
        cells.push(cell); cell = '';
      } else {
        cell += ch;
      }
    }
    cells.push(cell);
    return cells;
  });
  if (parsed.length === 0 || (parsed.length === 1 && parsed[0].every((c) => !c))) {
    return defaultTableRows();
  }
  const maxCols = Math.max(...parsed.map((r) => r.length));
  return parsed.map((r) => [...r, ...Array(maxCols - r.length).fill('')]);
}

const defaultTableRows = (): string[][] => Array(5).fill(null).map(() => Array(3).fill(''));

function tsvToRows(text: string): string[][] {
  const lines = text.split(/\r?\n/).filter((l) => l.length > 0);
  if (lines.length === 0) return defaultTableRows();
  const parsed = lines.map((l) => l.split('\t'));
  const maxCols = Math.max(...parsed.map((r) => r.length));
  return parsed.map((r) => [...r, ...Array(maxCols - r.length).fill('')]);
}

function markdownTableToRows(text: string): string[][] | null {
  const lines = text.split(/\r?\n/).filter((l) => l.trim().length > 0);
  if (lines.length < 2) return null;
  // separator line looks like |---|---| or :---:|
  const isSeparator = (l: string) => /^\s*\|?[\s|:-]+\|?\s*$/.test(l) && l.includes('-');
  const tableLines = lines.filter((l) => !isSeparator(l));
  if (tableLines.length === 0) return null;
  const parsed = tableLines.map((l) => {
    const trimmed = l.trim().replace(/^\|/, '').replace(/\|$/, '');
    return trimmed.split('|').map((c) => c.trim());
  });
  const maxCols = Math.max(...parsed.map((r) => r.length));
  return parsed.map((r) => [...r, ...Array(maxCols - r.length).fill('')]);
}

function parsePastedTable(text: string): string[][] | null {
  const trimmed = text.trim();
  if (!trimmed) return null;
  const mdResult = markdownTableToRows(trimmed);
  if (mdResult) return mdResult;
  if (trimmed.includes('\t')) return tsvToRows(trimmed);
  if (trimmed.includes('\n')) return csvToRows(trimmed);
  return null;
}

// ── Lexical plugins ────────────────────────────────────────────────────────────

function InitBodyPlugin({ body, transformers }: { body: string; transformers: Transformer[] }) {
  const [editor] = useLexicalComposerContext();
  const initialised = useRef(false);
  useEffect(() => {
    if (initialised.current) return;
    initialised.current = true;
    editor.update(() => {
      $convertFromMarkdownString(body, transformers);
    }, { tag: 'init-body' });
  }, [editor, body, transformers]);
  return null;
}

function SaveShortcutPlugin({ onSave }: { onSave: () => void }) {
  const [editor] = useLexicalComposerContext();
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === 's') { e.preventDefault(); onSave(); }
    };
    editor.getRootElement()?.addEventListener('keydown', handler);
    return () => editor.getRootElement()?.removeEventListener('keydown', handler);
  }, [editor, onSave]);
  return null;
}

function LexicalFindPlugin({
  activeMatch,
  enabled,
  navigationRequest,
}: {
  activeMatch: EditorFindMatch | null;
  enabled: boolean;
  navigationRequest: number;
}) {
  const [editor] = useLexicalComposerContext();

  useEffect(() => {
    if (!enabled || !activeMatch) return;

    editor.update(() => {
      const textNodes = $getRoot().getAllTextNodes();
      let cursor = 0;
      let anchor: { node: (typeof textNodes)[number]; offset: number } | null = null;
      let focus: { node: (typeof textNodes)[number]; offset: number } | null = null;

      for (const node of textNodes) {
        const text = node.getTextContent();
        const start = cursor;
        const end = start + text.length;
        if (!anchor && activeMatch.start >= start && activeMatch.start <= end) {
          anchor = { node, offset: activeMatch.start - start };
        }
        if (!focus && activeMatch.end >= start && activeMatch.end <= end) {
          focus = { node, offset: activeMatch.end - start };
        }
        cursor = end;
        if (anchor && focus) break;
      }

      if (!anchor || !focus) return;
      const selection = $createRangeSelection();
      selection.setTextNodeRange(anchor.node, anchor.offset, focus.node, focus.offset);
      $setSelection(selection);
    }, { tag: 'find-navigation' });

    requestAnimationFrame(() => {
      editor.focus();
      const selection = window.getSelection();
      const selectedNode = selection?.rangeCount ? selection.getRangeAt(0).startContainer : null;
      const element = selectedNode instanceof Element
        ? selectedNode
        : selectedNode?.parentElement ?? editor.getRootElement();
      element?.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'smooth' });
    });
  }, [activeMatch, editor, enabled, navigationRequest]);

  return null;
}

interface CompletionItem {
  label: string;
  insert: string;
}

// Hoisted so the editor's per-keystroke update listener doesn't reconstruct this regex literal
// on every text change.
const AUTOCOMPLETE_TOKEN_PATTERN = /(#([\w-]*)|@([\w-]*)|(?:due|start|done|loc|waiting|blocked-by):([\w-]*))$/;

const LOCKED_NOTE_DRAFT_PREFIX = 'syllepsis.lockedDraft';

function editorStorage(): Storage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

function stableTextHash(text: string): string {
  let hash = 2166136261;
  for (let index = 0; index < text.length; index++) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(16);
}

function lockedDraftKey(note: NoteDto): string {
  return `${LOCKED_NOTE_DRAFT_PREFIX}.${note.id}.${stableTextHash(note.body)}`;
}

function readLockedDraft(note: NoteDto): string | null {
  return editorStorage()?.getItem(lockedDraftKey(note)) ?? null;
}

function writeLockedDraft(note: NoteDto, draftBody: string) {
  editorStorage()?.setItem(lockedDraftKey(note), draftBody);
}

function removeLockedDraft(note: NoteDto) {
  editorStorage()?.removeItem(lockedDraftKey(note));
}

function AutocompletePlugin({
  categories,
  notes,
}: {
  categories: Category[];
  notes: NoteDto[];
}) {
  const [editor] = useLexicalComposerContext();
  const [token, setToken] = useState('');
  const [locations, setLocations] = useState<LookupEntry[]>([]);

  useEffect(() => {
    api.locationLookup().then(setLocations).catch(() => setLocations([]));
  }, []);

  useEffect(() => editor.registerUpdateListener(({ editorState }) => {
    editorState.read(() => {
      const selection = $getSelection();
      if (!$isRangeSelection(selection) || !selection.isCollapsed()) {
        setToken('');
        return;
      }
      const anchor = selection.anchor;
      const text = anchor.getNode().getTextContent().slice(0, anchor.offset);
      const match = text.match(AUTOCOMPLETE_TOKEN_PATTERN);
      setToken(match?.[0] ?? '');
    });
  }), [editor]);

  const completions = useMemo<CompletionItem[]>(() => {
    if (!token) return [];
    if (token.startsWith('#')) {
      const prefix = token.slice(1).toLowerCase();
      return categories
        .filter((category) => category.name.toLowerCase().startsWith(prefix))
        .slice(0, 6)
        .map((category) => ({ label: `#${category.name}`, insert: `#${category.name}` }));
    }
    if (token.startsWith('@')) {
      const prefix = token.slice(1).toLowerCase();
      return notes
        .filter((note) => note.id.toLowerCase().includes(prefix) || note.title.toLowerCase().includes(prefix))
        .slice(0, 6)
        .map((note) => ({ label: `${note.title || note.id}`, insert: `@${note.id}` }));
    }
    const [kind, value = ''] = token.split(':');
    const prefix = value.toLowerCase();
    if (kind === 'loc') {
      return locations
        .filter((location) => location.name.toLowerCase().startsWith(prefix))
        .slice(0, 6)
        .map((location) => ({ label: `loc:${location.name}`, insert: `loc:${location.name}` }));
    }
    if (kind === 'waiting' || kind === 'blocked-by') {
      return notes
        .filter((note) => note.metadata.classification.kind === 'todo')
        .filter((note) => note.id.toLowerCase().includes(prefix) || note.title.toLowerCase().includes(prefix))
        .slice(0, 6)
        .map((note) => ({ label: `${kind}:${note.title || note.id}`, insert: `${kind}:${note.id}` }));
    }
    if (kind === 'due' || kind === 'start' || kind === 'done') {
      const today = new Date();
      const tomorrow = new Date(today.getTime() + 86_400_000);
      const fmt = (date: Date) => date.toISOString().slice(0, 10);
      return [
        { label: `${kind}:${fmt(today)}`, insert: `${kind}:${fmt(today)}` },
        { label: `${kind}:${fmt(tomorrow)}`, insert: `${kind}:${fmt(tomorrow)}` },
      ];
    }
    return [];
  }, [categories, locations, notes, token]);

  const applyCompletion = useCallback((completion: CompletionItem) => {
    editor.update(() => {
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) return;
      selection.insertText(completion.insert.slice(token.length));
    });
    setToken('');
  }, [editor, token]);

  if (completions.length === 0) return null;
  return (
    <div className="editor-autocomplete-menu">
      {completions.map((completion) => (
        <button
          key={completion.insert}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => applyCompletion(completion)}
        >
          {completion.label}
        </button>
      ))}
    </div>
  );
}

// ── Editor ─────────────────────────────────────────────────────────────────────

interface Props {
  noteId: string;
  initialMode?: NoteScreenMode;
}

// Keyed by note id so every note gets a fresh editor instance. Reusing one instance across notes
// let a late save or the unmount flush pair one note's id with another note's title, body, table
// rows, or drawing, and write that mix to disk.
export function Editor(props: Props) {
  return <NoteEditor key={props.noteId} {...props} />;
}

function NoteEditor({ noteId, initialMode = 'edit' }: Props) {
  const {
    closeEditor, openEditor, setCategories, setActiveCategory, setView, categories,
    pluginRenderLanguages, pluginsLoaded, noteReloadSignal, commentaryFocusId, clearCommentaryFocus,
    editorFocusMode, setEditorFocusMode, setSidebarOpen, setDesktopSidebarCollapsed,
    notifyLlmJobSubmitted,
  } = useStore();

  // Map plugin-claimed code languages to a rendered PluginBlockNode; all other code fences keep
  // the built-in behavior. Used for both import (init) and export (save) so the markdown round-trips.
  const transformers = useMemo<Transformer[]>(() => {
    const pluginTransformer = createPluginCodeTransformer(pluginRenderLanguages);
    return pluginTransformer ? [pluginTransformer, ...TRANSFORMERS] : TRANSFORMERS;
  }, [pluginRenderLanguages]);
  const transformersRef = useRef(transformers);
  transformersRef.current = transformers;
  const [note, setNote] = useState<NoteDto | null>(null);
  const noteRef = useRef<NoteDto | null>(null);
  noteRef.current = note;
  const [title, setTitle] = useState('');
  const [summary, setSummary] = useState('');
  const [body, setBody] = useState('');
  const [rows, setRows] = useState<string[][]>([]);
  const [allNotes, setAllNotes] = useState<NoteDto[]>([]);
  const [reloadKey, setReloadKey] = useState(0);
  const [mode, setMode] = useState<NoteScreenMode>(initialMode);
  const [rawText, setRawText] = useState('');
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
  const summaryRef = useRef<HTMLTextAreaElement | null>(null);
  const [summaryExpanded, setSummaryExpanded] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [revision, setRevision] = useState(0);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [noteActivity, setNoteActivity] = useState<NoteSyncActivity | null>(null);
  const [imageData, setImageData] = useState<string | null>(null);
  const [neighbors, setNeighbors] = useState<NoteNeighbors>({});
  const [charCount, setCharCount] = useState<number | null>(null);
  const [embeddingDetails, setEmbeddingDetails] = useState<NoteEmbeddingDetails | null>(null);
  const [findOpen, setFindOpen] = useState(false);
  const [findPattern, setFindPattern] = useState('');
  const [findIndex, setFindIndex] = useState(0);
  const [editModeSearchText, setEditModeSearchText] = useState('');
  const [findHasNavigated, setFindHasNavigated] = useState(false);
  const [findNavigationRequest, setFindNavigationRequest] = useState(0);
  const [mergeDialogOpen, setMergeDialogOpen] = useState(false);
  const [splitDialogOpen, setSplitDialogOpen] = useState(false);
  const [forking, setForking] = useState(false);
  const [commentaryOpen, setCommentaryOpen] = useState(false);
  const [commentaryCount, setCommentaryCount] = useState(0);
  const [proposalDraftDirty, setProposalDraftDirty] = useState(false);
  const [submittingProposal, setSubmittingProposal] = useState(false);
  const [unlockDelayHours, setUnlockDelayHours] = useState(24);
  const [relatedNotesCollapsed, setRelatedNotesCollapsed] = useState(() =>
    typeof window !== 'undefined' && !!window.matchMedia?.('(max-width: 720px)').matches,
  );

  useEffect(() => {
    setNote(null);
    setRows([]);
    setMode(initialMode);
    setRawText('');
    setDirty(false);
    setProposalDraftDirty(false);
    api.getNote(noteId)
      .then(async (n) => {
        const locked = !!(n.metadata.lifecycle?.lock && n.metadata.lifecycle.lock !== 'none');
        const restoredDraft = locked ? readLockedDraft(n) : null;
        const displayedBody = restoredDraft ?? n.body;
        setNote(n);
        setTitle(n.title);
        setSummary(n.summary);
        setBody(displayedBody);
        applyCurrentBody(displayedBody);
        setEditModeSearchText(displayedBody);
        if (initialMode === 'source') setRawText(displayedBody);
        if (restoredDraft !== null && restoredDraft !== n.body) setProposalDraftDirty(true);
        if (n.type === 'table') {
          const data = await api.readTableData(noteId);
          setRows(data.length > 0 ? data : defaultTableRows());
        }
      })
      .catch((e) => setError(String(e)));
  }, [applyCurrentBody, initialMode, noteId, noteReloadSignal]);

  // PIN-locked notes (privacy-security.md "PIN-Locked Notes"): re-fetch once the session unlocks
  // while this note's placeholder is showing, so the real content appears without a manual reload.
  const pinLockUnlocked = usePinLockStore((s) => s.status?.unlocked ?? false);
  useEffect(() => {
    if (!note || !note.pin_locked || note.unlocked || !pinLockUnlocked) return;
    api.getNote(noteId).then((n) => {
      setNote(n);
      setTitle(n.title);
      setSummary(n.summary);
      setBody(n.body);
      applyCurrentBody(n.body);
      setEditModeSearchText(n.body);
    }).catch(() => {});
  }, [applyCurrentBody, pinLockUnlocked, note, noteId]);

  useEffect(() => {
    api.listNotes().then(setAllNotes).catch(() => {});
  }, [noteId]);

  useEffect(() => {
    api.noteNeighbors(noteId).then(setNeighbors).catch(() => setNeighbors({}));
    api.noteEmbeddingDetails(noteId).then(setEmbeddingDetails).catch(() => setEmbeddingDetails(null));
    api.listCommentary(noteId).then((items) => setCommentaryCount(items.length)).catch(() => setCommentaryCount(0));
  }, [noteId]);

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
    setNoteActivity(null);
    api.noteSyncActivity(noteId).then(setNoteActivity).catch(() => {});
  }, [noteId]);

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

  // Grow the summary field to fit its wrapped content while it's being edited.
  const autoSizeSummary = useCallback(() => {
    const el = summaryRef.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${el.scrollHeight}px`;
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
  isLockedRef.current = !!(note?.metadata.lifecycle?.lock && note.metadata.lifecycle.lock !== 'none');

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
      const markdown = $convertToMarkdownString(transformersRef.current);
      const editorPlainText = $getRoot().getAllTextNodes().map((node) => node.getTextContent()).join('');
      flushedMarkdown = markdown;
      applyCurrentBody(markdown);
      setEditModeSearchText(editorPlainText);
      const currentNote = noteRef.current;
      if (currentNote?.metadata.lifecycle?.lock && currentNote.metadata.lifecycle.lock !== 'none') {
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
  const rawTextRef = useRef('');
  rawTextRef.current = rawText;
  const rowsRef = useRef<string[][]>([]);
  rowsRef.current = rows;
  const noteTypeRef = useRef<string>('');
  if (note) noteTypeRef.current = note.type;
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
  // Drawing: getSvg function exposed by DrawingEditor (null when not mounted).
  const drawingSvgRef = useRef<(() => Promise<string | null>) | null>(null);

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
    // Capture all content synchronously, before the first await: the save queue compares edit
    // revisions against this exact moment to decide whether the note can be marked clean.
    // Flushing guarantees keystrokes the coalescing timer hasn't converted yet are included.
    const latestBodyMarkdown = readLatestBodyMarkdown();
    const titleAtSnapshot = titleRef.current;
    const summaryAtSnapshot = summaryTextRef.current;
    const noteType = noteTypeRef.current;
    const editingSourceText = modeRef.current === 'source';
    const rawTextAtSnapshot = rawTextRef.current;
    let tableRowsAtSnapshot = rowsRef.current;
    if (noteType === 'table' && editingSourceText) {
      // Source mode edits only rawText; saving rowsRef would silently drop the typed CSV.
      const parsedCsv = parseCsvForSave(rawTextAtSnapshot);
      if (!parsedCsv.ok) {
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
        await api.saveTableData(noteId, tableRowsAtSnapshot);
        const updated = await api.updateNote({
          ...noteAtSnapshot,
          title: titleAtSnapshot,
          summary: summaryAtSnapshot,
          body: '',
        });
        noteRef.current = updated;
        setNote(updated);
        if (editingSourceText) setRows(tableRowsAtSnapshot);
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
          baseline_body: latestNote.body,
        });
        noteRef.current = metaUpdated;
        setNote(metaUpdated);
        setBody(metaUpdated.body);
        applyCurrentBody(metaUpdated.body);
      } else {
        // Locked notes: send back the stored body so the draft stays local.
        const isNoteLocked = !!(noteAtSnapshot.metadata.lifecycle?.lock && noteAtSnapshot.metadata.lifecycle.lock !== 'none');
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
          baseline_body: noteAtSnapshot.body,
        });
        noteRef.current = updated;
        setNote(updated);
        if (!isNoteLocked && updated.body !== nextBody) {
          setBody(updated.body);
          setRawText(updated.body);
          applyCurrentBody(updated.body);
          setReloadKey((key) => key + 1);
          setMode('read');
          setCommentaryOpen(true);
          api.listCommentary(noteId).then((items) => setCommentaryCount(items.length)).catch(() => {});
        }
        api.allCategories().then(setCategories).catch(() => {});
      }
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      setSaving(false);
    }
  }, [noteId, setCategories, applyCurrentBody, readLatestBodyMarkdown]);

  const markNoteClean = useCallback(() => {
    setDirty(false);
    dirtyRef.current = false;
  }, []);
  const readEditRevision = useCallback(() => editRevisionRef.current, []);
  // Stable for the component's lifetime; resolves true once the latest content is on disk.
  const { save } = useSerializedSave({
    persistLatestContent: persistLatestNoteContent,
    readEditRevision,
    markClean: markNoteClean,
  });
  const saveRef = useRef(save);
  saveRef.current = save;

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

  // Flush a pending save when the editor unmounts (e.g. switching to Settings or another view
  // mid-edit, which clears the autosave debounce). Without this, up to 1.5s of edits could be lost.
  useEffect(() => () => {
    flushPendingBody();
    if (dirtyRef.current) void saveRef.current();
    if (bodyComputeTimerRef.current) clearTimeout(bodyComputeTimerRef.current);
    void api.noteEditingFinished(noteId);
  }, [flushPendingBody, noteId]);

  // Gate for actions that leave or rewrite the note: true when nothing is unsaved or the save
  // landed. Callers must abort on false so the user's unsaved text stays in the editor.
  const persistBeforeLeaving = useCallback(async (): Promise<boolean> => {
    if (!dirtyRef.current) return true;
    return saveRef.current();
  }, []);

  const handleBack = useCallback(async () => {
    if (!(await persistBeforeLeaving())) return;
    await api.noteEditingFinished(noteId).catch(() => {});
    closeEditor();
  }, [closeEditor, noteId, persistBeforeLeaving]);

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
    if (!window.confirm(message)) return;
    try {
      if (isImageObject) {
        await api.deleteImageObjectNow(noteId);
      } else {
        await api.requestDeletion(noteId);
      }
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
        setRows(csvToRows(rawTextRef.current));
      } else {
        const text = rawTextRef.current;
        setBody(text);
        applyCurrentBody(text);
        setReloadKey((k) => k + 1);
      }
    } else if (nextMode === 'source') {
      const text = noteTypeRef.current === 'table'
        ? rowsToCsv(rowsRef.current)
        : latestBodyMarkdown;
      setRawText(text);
    } else if (mode === 'edit') {
      setBody(latestBodyMarkdown);
    }
    setMode(nextMode);
  }, [applyCurrentBody, mode, readLatestBodyMarkdown]);

  // Table grid callbacks (only used when note.type === 'table')
  const updateCell = useCallback((r: number, c: number, value: string) => {
    setRows((prev) => { const next = prev.map((row) => [...row]); next[r][c] = value; return next; });
    markDirty();
  }, [markDirty]);

  const addRow = useCallback(() => {
    setRows((prev) => [...prev, Array(prev[0]?.length ?? 3).fill('')]);
    markDirty();
  }, [markDirty]);

  const removeRow = useCallback(() => {
    setRows((prev) => prev.length > 1 ? prev.slice(0, -1) : prev);
    markDirty();
  }, [markDirty]);

  const addCol = useCallback(() => {
    setRows((prev) => prev.map((row) => [...row, '']));
    markDirty();
  }, [markDirty]);

  const removeCol = useCallback(() => {
    setRows((prev) => (prev[0]?.length ?? 0) > 1 ? prev.map((row) => row.slice(0, -1)) : prev);
    markDirty();
  }, [markDirty]);

  const handleCellKeyDown = useCallback((
    e: React.KeyboardEvent<HTMLInputElement>, r: number, c: number,
  ) => {
    const colCount = rowsRef.current[0]?.length ?? 0;
    const rowCount = rowsRef.current.length;
    let tr = r, tc = c;
    if (e.key === 'ArrowRight' && c < colCount - 1) tc = c + 1;
    else if (e.key === 'ArrowLeft' && c > 0) tc = c - 1;
    else if (e.key === 'ArrowDown' && r < rowCount - 1) tr = r + 1;
    else if (e.key === 'ArrowUp' && r > 0) tr = r - 1;
    else if (e.key === 'Tab') {
      e.preventDefault();
      if (e.shiftKey) { if (c > 0) tc = c - 1; else if (r > 0) { tr = r - 1; tc = colCount - 1; } }
      else { if (c < colCount - 1) tc = c + 1; else if (r < rowCount - 1) { tr = r + 1; tc = 0; } }
    } else { return; }
    document.querySelector<HTMLInputElement>(`[data-cell="${tr}-${tc}"]`)?.focus();
  }, []);

  const handleTablePaste = useCallback((e: React.ClipboardEvent) => {
    const text = e.clipboardData.getData('text');
    const parsed = parsePastedTable(text);
    if (!parsed) return;
    e.preventDefault();
    setRows(parsed);
    markDirty();
  }, [markDirty]);

  const unwrapWholeNoteFence = useCallback(() => {
    const detected = detectAccidentalWholeNoteCodeFence(
      modeRef.current === 'source' ? rawTextRef.current : body,
    );
    if (!detected) return;
    setBody(detected.innerMarkdown);
    setRawText(detected.innerMarkdown);
    applyCurrentBody(detected.innerMarkdown);
    markDirty();
  }, [applyCurrentBody, body, markDirty]);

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

  const handleMerge = useCallback(async (sourceIds: string[]) => {
    if (!note) return;
    if (sourceIds.length === 0) return;
    // Merge reads the on-disk body, so unsaved text would be silently left out.
    if (!(await persistBeforeLeaving())) return;
    try {
      const updated = await api.mergeNotes({
        target_note_id: note.id,
        source_note_ids: sourceIds,
      });
      setNote(updated);
      setTitle(updated.title);
      setSummary(updated.summary);
      setBody(updated.body);
      applyCurrentBody(updated.body);
      setReloadKey((key) => key + 1);
      setDirty(false);
      setMode('read');
      api.allCategories().then(setCategories).catch(() => {});
    } catch (error) {
      setError(String(error));
    }
  }, [applyCurrentBody, note, persistBeforeLeaving, setCategories]);

  const handleSplit = useCallback(async (splitAt: number, secondTitle?: string) => {
    if (!note || note.type === 'table' || note.type === 'picture' || note.type === 'drawing') return;
    flushPendingBody();
    if (!Number.isFinite(splitAt) || splitAt < 0) {
      setError('Split offset must be a non-negative number.');
      return;
    }
    // The split offset was computed from the editor text; splitting an older on-disk body would
    // cut at the wrong place.
    if (!(await persistBeforeLeaving())) return;
    try {
      const result = await api.splitNote({ note_id: note.id, split_at: splitAt, second_title: secondTitle || null });
      setNote(result.first);
      setTitle(result.first.title);
      setSummary(result.first.summary);
      setBody(result.first.body);
      applyCurrentBody(result.first.body);
      setReloadKey((key) => key + 1);
      setDirty(false);
      setMode('read');
      api.noteNeighbors(note.id).then(setNeighbors).catch(() => {});
    } catch (error) {
      setError(String(error));
    }
  }, [applyCurrentBody, flushPendingBody, note, persistBeforeLeaving]);

  const handleFork = useCallback(async () => {
    if (!note || forking) return;
    if (!(await persistBeforeLeaving())) return;
    setForking(true);
    setError(null);
    try {
      const forked = await api.forkNote(note.id);
      openEditor(forked.id, 'edit');
    } catch (error) {
      setError(String(error));
    } finally {
      setForking(false);
    }
  }, [forking, note, openEditor, persistBeforeLeaving]);

  const handleCommentaryApplied = useCallback((updated: NoteDto) => {
    setNote(updated);
    setTitle(updated.title);
    setSummary(updated.summary);
    setBody(updated.body);
    applyCurrentBody(updated.body);
    setReloadKey((key) => key + 1);
    setDirty(false);
    setProposalDraftDirty(false);
    setMode('read');
    api.listCommentary(updated.id).then((items) => setCommentaryCount(items.length)).catch(() => {});
  }, [applyCurrentBody]);

  const discardDraft = useCallback(() => {
    if (!note) return;
    removeLockedDraft(note);
    setBody(note.body);
    setRawText(note.body);
    applyCurrentBody(note.body);
    setReloadKey((k) => k + 1);
    setProposalDraftDirty(false);
  }, [applyCurrentBody, note]);

  const submitProposal = useCallback(async () => {
    if (!note) return;
    // A proposal on a locked note is the only record of the user's draft, so it must carry the
    // post-flush markdown rather than the closure's pre-flush copy.
    const draftBody = readLatestBodyMarkdown();
    setSubmittingProposal(true);
    setError(null);
    try {
      const commentary = await api.createCommentary(noteId, 'proposal', draftBody);
      if (note.metadata.lifecycle?.lock === 'fact_check_gate') {
        void api.enqueueLlmJob({
          target_note_id: noteId,
          task: 'fact_check',
          store_result_as_commentary: true,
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
    setDesktopSidebarCollapsed(enteringFocusMode);
    if (enteringFocusMode) setRelatedNotesCollapsed(true);
  }, [editorFocusMode, setDesktopSidebarCollapsed, setEditorFocusMode, setSidebarOpen]);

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
  const isLocked = !!(note.metadata.lifecycle?.lock && note.metadata.lifecycle.lock !== 'none');
  const isPinLockedAndHidden = !!note.pin_locked && !note.unlocked;
  const colCount = rows[0]?.length ?? 0;

  const editorConfig: InitialConfigType = {
    namespace: `note-${noteId}`,
    nodes: [CategoryNode, ClozeNode, PluginBlockNode, HeadingNode, QuoteNode, ListNode, ListItemNode, CodeNode, CodeHighlightNode, LinkNode],
    onError: (err) => setError(err.message),
    theme: {
      root: 'lexical-root',
      paragraph: 'lexical-paragraph',
      heading: { h2: 'lexical-h2', h3: 'lexical-h3' },
      quote: 'lexical-quote',
      list: { ul: 'lexical-list-ul', ol: 'lexical-list-ol', listitem: 'lexical-listitem' },
      text: { bold: 'lexical-bold', italic: 'lexical-italic', underline: 'lexical-underline', code: 'lexical-code-inline', strikethrough: 'lexical-strikethrough' },
    },
  };

  return (
    <div className={`editor-container selectable${editorFocusMode ? ' editor-container--focus' : ''}`}>
      {/* ── Top toolbar (single row) ── */}
      <div className="editor-toolbar">
        <div className="editor-toolbar-nav">
          <button className="editor-back" onClick={handleBack}>
            <Icon name="arrow_back" size={16} />
            <span>Back</span>
          </button>
          <span className="editor-actions-secondary editor-actions-nav">
            <button
              className="editor-nav-btn"
              disabled={!neighbors.previous}
              title={neighbors.previous ? `Previous: ${displayNeighbor(neighbors.previous)}` : 'No previous sorted note'}
              onClick={() => neighbors.previous && void openNeighborNote(neighbors.previous.id)}
            >
              <Icon name="chevron_left" size={18} />
            </button>
            <button
              className="editor-nav-btn"
              disabled={!neighbors.next}
              title={neighbors.next ? `Next: ${displayNeighbor(neighbors.next)}` : 'No next sorted note'}
              onClick={() => neighbors.next && void openNeighborNote(neighbors.next.id)}
            >
              <Icon name="chevron_right" size={18} />
            </button>
          </span>
          <NoteModeSwitcher mode={mode} disabled={isImageObject} onChange={switchMode} />
        </div>
        <div className="editor-toolbar-actions">
          <span className="editor-actions-secondary">
            <button className="editor-tool-btn" onClick={() => setFindOpen((open) => !open)} title="Find in note">
              <Icon name="search" size={16} />
            </button>
            <button
              className="editor-tool-btn editor-commentary-btn"
              onClick={() => {
                setCommentaryOpen((open) => !open);
                clearCommentaryFocus();
              }}
              title="Open commentary"
            >
              <Icon name="forum" size={16} />
              {commentaryCount > 0 && <span className="editor-commentary-count">{commentaryCount}</span>}
            </button>
            <button
              className="editor-tool-btn"
              onClick={() => setMergeDialogOpen(true)}
              title={note.pin_locked ? 'PIN-locked notes cannot be merged' : 'Merge another note into this note'}
              disabled={note.pin_locked}
            >
              Merge
            </button>
            <button
              className="editor-tool-btn"
              onClick={handleFork}
              title={note.pin_locked ? 'PIN-locked notes cannot be forked' : 'Duplicate this note'}
              disabled={forking || note.pin_locked}
              aria-busy={forking}
            >
              <Icon name="content_copy" size={14} />
              Fork
            </button>
            <button
              className="editor-tool-btn"
              onClick={() => {
                flushPendingBody();
                setSplitDialogOpen(true);
              }}
              title={note.pin_locked ? 'PIN-locked notes cannot be split' : 'Split this note at an offset'}
              disabled={isTable || isImageObject || note.pin_locked}
            >
              Split
            </button>
            <LlmToolsMenu noteId={noteId} />
            <button className="editor-delete-btn" onClick={handleDelete} title="Delete note">
              <Icon name="delete" size={16} />
            </button>
          </span>
          <button
            className="editor-tool-btn editor-focus-btn"
            onClick={toggleEditorFocusMode}
            title={editorFocusMode ? 'Exit focus mode' : 'Focus mode'}
            aria-pressed={editorFocusMode}
          >
            <Icon name={editorFocusMode ? 'close_fullscreen' : 'center_focus_strong'} size={16} />
          </button>
          {dirty && <span className="editor-dirty-dot" title="Unsaved changes" />}
          <button className="editor-save-btn" onClick={() => void save()} disabled={saving || !dirty}>
            {saving ? 'Saving…' : 'Save'}
          </button>
        </div>
      </div>

      {error && <div className="editor-error-banner">{error}</div>}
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

      {/* ── Meta panel (shared by all types) ── */}
      <div className="editor-meta">
        <div className="editor-title-row">
          <input
            className="editor-title"
            value={title}
            readOnly={mode === 'read'}
            onChange={(e) => { setTitle(e.target.value); markDirty(); }}
            placeholder="Note title…"
          />
          <span className="editor-type-badge">{note.type}</span>
          {noteActivity && (
            <span className="editor-activity-chip" title={noteActivity.detail}>
              {activityLabel(noteActivity.kind)} {formatRelativeTime(noteActivity.happened_at)}
            </span>
          )}
        </div>
        {!isPinLockedAndHidden && (mode !== 'read' || summary) && (
          <textarea
            ref={summaryRef}
            rows={1}
            className={`editor-summary${summaryExpanded ? ' editor-summary--expanded' : ''}`}
            value={summary}
            readOnly={mode === 'read'}
            title={summary || undefined}
            onChange={(e) => {
              setSummary(e.target.value);
              markDirty();
              if (summaryExpanded) autoSizeSummary();
            }}
            onFocus={() => {
              setSummaryExpanded(true);
              requestAnimationFrame(autoSizeSummary);
            }}
            onBlur={() => {
              setSummaryExpanded(false);
              if (summaryRef.current) summaryRef.current.style.height = '';
            }}
            placeholder="One-line summary (optional)…"
          />
        )}
        <div className="editor-categories">
          {note.categories.map((c) => (
            <button
              key={c}
              className="editor-category-chip"
              onClick={() => {
                setActiveCategory(c);
                setView('category');
              }}
            >
              #{c}
            </button>
          ))}
        </div>
        <MetaPanel note={note} categories={categories} allNotes={allNotes} embeddingDetails={embeddingDetails} onChange={handleMetaChange} />
      </div>

      {/* ── Body / Data area ── */}
      {accidentalWholeNoteFence && !isTable && !isImageObject && (
        <div className="editor-repair-banner">
          <span>This note is stored as one fenced code block, so its markdown is shown as code.</span>
          <button type="button" onClick={unwrapWholeNoteFence}>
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
                <button onClick={() => void submitProposal()} disabled={submittingProposal}>
                  {submittingProposal ? 'Submitting…' : 'Submit proposal'}
                </button>
                <button onClick={discardDraft} disabled={submittingProposal}>
                  Discard draft
                </button>
              </div>
            </>
          ) : (
            <span>This note is locked — edits will be staged as a proposal before applying.</span>
          )}
        </div>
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
                <img src={imageData} alt={title || note.asset?.original_filename || 'Imported image'} />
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
            className="editor-read-body"
            findPattern={findPattern}
            findMatchIndex={findIndex}
          />
        </div>
      ) : isTable && mode !== 'source' ? (
        // Table: spreadsheet grid
        <div className="table-editor-area">
          <div className="table-editor-controls">
            <button className="table-ctrl-btn" onClick={addRow}>+ Row</button>
            <button className="table-ctrl-btn" onClick={removeRow} disabled={rows.length <= 1}>− Row</button>
            <div className="table-ctrl-divider" />
            <button className="table-ctrl-btn" onClick={addCol}>+ Col</button>
            <button className="table-ctrl-btn" onClick={removeCol} disabled={colCount <= 1}>− Col</button>
          </div>
          <div className="table-editor-scroll" onPaste={handleTablePaste}>
            <table className="table-grid">
              <tbody>
                {rows.map((row, r) => (
                  <tr key={r} className={r === 0 ? 'table-header-row' : ''}>
                    {row.map((cell, c) => (
                      <td key={c} className="table-grid-cell">
                        <input
                          className="table-cell-input"
                          value={cell}
                          data-cell={`${r}-${c}`}
                          onChange={(e) => updateCell(r, c, e.target.value)}
                          onKeyDown={(e) => handleCellKeyDown(e, r, c)}
                        />
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      ) : mode === 'source' ? (
        // Raw textarea (markdown for text notes, CSV for table notes)
        <div className="editor-body-wrap">
          <textarea
            ref={rawTextareaRef}
            className="editor-raw-textarea"
            value={rawText}
            onChange={(e) => {
              const value = e.target.value;
              setRawText(value);
              applyCurrentBody(value);
              if (isLocked && note) {
                writeLockedDraft(note, value);
                setProposalDraftDirty(true);
              } else {
                markDirty();
              }
            }}
            spellCheck={false}
          />
          <BodyStats count={charCount} visible={!isImageObject} />
        </div>
      ) : !pluginsLoaded ? (
        // Hold until list_plugins() settles so InitBodyPlugin fires with the correct transformers.
        <div className="editor-body-wrap"><div className="editor-loading">Loading…</div></div>
      ) : (
        // Text note: Lexical rich text editor
        <LexicalComposer key={`${noteId}-${reloadKey}`} initialConfig={editorConfig}>
          <Toolbar />
          <AutocompletePlugin categories={categories} notes={allNotes} />
          <div className="editor-body-wrap">
            <RichTextPlugin
              contentEditable={<ContentEditable className="lexical-content-editable" />}
              placeholder={<div className="lexical-placeholder">Write the note body here…</div>}
              ErrorBoundary={({ onError, children }) => {
                try { return <>{children}</>; }
                catch (e) { onError(e as Error); return null; }
              }}
            />
            <BodyStats count={charCount} visible={!isImageObject} />
          </div>
          <HistoryPlugin />
          <ListPlugin />
          <MarkdownShortcutPlugin transformers={transformers} />
          <OnChangePlugin onChange={handleEditorChange} />
          <InitBodyPlugin body={body} transformers={transformers} />
          <SaveShortcutPlugin onSave={save} />
          <LexicalFindPlugin
            activeMatch={activeFindMatch}
            enabled={findOpen && mode === 'edit' && findHasNavigated}
            navigationRequest={findNavigationRequest}
          />
        </LexicalComposer>
      )}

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
          onCountChange={setCommentaryCount}
          unlockDelayHours={unlockDelayHours}
        />
      )}
      {!commentaryOpen && (
        <RelatedCarousel
          noteId={noteId}
          collapsed={relatedNotesCollapsed}
          onCollapsedChange={setRelatedNotesCollapsed}
        />
      )}
      {mergeDialogOpen && (
        <MergeDialog
          target={note}
          allNotes={allNotes}
          onClose={() => setMergeDialogOpen(false)}
          onMerge={(sourceIds) => {
            setMergeDialogOpen(false);
            void handleMerge(sourceIds);
          }}
        />
      )}
      {splitDialogOpen && (
        <SplitDialog
          body={currentBody}
          defaultOffset={mode === 'source' ? rawTextareaRef.current?.selectionStart ?? rawText.length : currentBody.length}
          onClose={() => setSplitDialogOpen(false)}
          onSplit={(splitAt, secondTitle) => {
            setSplitDialogOpen(false);
            void handleSplit(splitAt, secondTitle);
          }}
        />
      )}
    </div>
  );
}

function activityLabel(kind: string) {
  if (kind === 'external_update') return 'External update';
  if (kind === 'remote_loro_merge') return 'Remote Loro merge';
  if (kind === 'conflict_detected') return 'Conflict copy';
  return kind.replaceAll('_', ' ');
}

function isImageObjectType(type: string) {
  return type === 'picture' || type === 'drawing';
}

function displayNeighbor(neighbor: { title: string; summary: string }) {
  return neighbor.title || neighbor.summary || '(untitled)';
}

function centerTextareaSelection(textarea: HTMLTextAreaElement, text: string, offset: number) {
  const markerTop = measureTextareaOffsetTop(textarea, text, offset);
  textarea.scrollTop = Math.max(0, markerTop - textarea.clientHeight / 2);
}

function measureTextareaOffsetTop(textarea: HTMLTextAreaElement, text: string, offset: number): number {
  const style = getComputedStyle(textarea);
  const mirror = document.createElement('div');
  const marker = document.createElement('span');
  const before = text.slice(0, offset);

  mirror.style.position = 'fixed';
  mirror.style.left = '-10000px';
  mirror.style.top = '0';
  mirror.style.visibility = 'hidden';
  mirror.style.width = `${textarea.clientWidth}px`;
  mirror.style.boxSizing = style.boxSizing;
  mirror.style.padding = style.padding;
  mirror.style.border = style.border;
  mirror.style.font = style.font;
  mirror.style.letterSpacing = style.letterSpacing;
  mirror.style.lineHeight = style.lineHeight;
  mirror.style.whiteSpace = 'pre-wrap';
  mirror.style.overflowWrap = 'break-word';
  mirror.style.wordBreak = style.wordBreak;
  mirror.style.tabSize = style.tabSize;

  mirror.append(document.createTextNode(before));
  marker.textContent = text[offset] ?? '.';
  mirror.append(marker);
  document.body.append(mirror);
  const top = marker.offsetTop;
  mirror.remove();
  return top;
}

function NoteModeSwitcher({
  mode,
  disabled,
  onChange,
}: {
  mode: NoteScreenMode;
  disabled: boolean;
  onChange: (mode: NoteScreenMode) => void;
}) {
  if (disabled) return null;
  const modes: NoteScreenMode[] = ['read', 'edit', 'source'];
  return (
    <div className="editor-mode-switcher" role="tablist" aria-label="Note mode">
      {modes.map((candidate) => (
        <button
          key={candidate}
          className={candidate === mode ? 'active' : ''}
          onClick={() => onChange(candidate)}
          aria-pressed={candidate === mode}
        >
          {candidate}
        </button>
      ))}
    </div>
  );
}

function FindBar({
  pattern,
  matchCount,
  matchIndex,
  onPatternChange,
  onNext,
  onPrevious,
  onClose,
}: {
  pattern: string;
  matchCount: number;
  matchIndex: number;
  onPatternChange: (pattern: string) => void;
  onNext: () => void;
  onPrevious: () => void;
  onClose: () => void;
}) {
  return (
    <div className="editor-find-bar">
      <input
        autoFocus
        value={pattern}
        onChange={(event) => onPatternChange(event.target.value)}
        placeholder="Find in note"
      />
      <span className="editor-find-count">
        {matchCount > 0 ? `${matchIndex + 1}/${matchCount}` : '0/0'}
      </span>
      <button onClick={onPrevious} disabled={matchCount === 0} title="Previous match">
        <Icon name="keyboard_arrow_up" size={16} />
      </button>
      <button onClick={onNext} disabled={matchCount === 0} title="Next match">
        <Icon name="keyboard_arrow_down" size={16} />
      </button>
      <button onClick={onClose} title="Close find">
        <Icon name="close" size={16} />
      </button>
    </div>
  );
}

function MergeDialog({
  target,
  allNotes,
  onClose,
  onMerge,
}: {
  target: NoteDto;
  allNotes: NoteDto[];
  onClose: () => void;
  onMerge: (sourceIds: string[]) => void;
}) {
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState<string[]>([]);
  const candidates = useMemo(() => {
    const q = query.trim().toLowerCase();
    return allNotes
      .filter((note) => note.id !== target.id)
      // PIN-locked notes store ciphertext in summary/body — merging one in (in either direction)
      // would splice ciphertext together with unrelated text and corrupt it irrecoverably.
      .filter((note) => !note.pin_locked)
      .filter((note) => !q || note.id.toLowerCase().includes(q) || note.title.toLowerCase().includes(q) || note.summary.toLowerCase().includes(q))
      .slice(0, 40);
  }, [allNotes, query, target.id]);

  const toggle = (id: string) => {
    setSelected((current) => current.includes(id)
      ? current.filter((candidate) => candidate !== id)
      : [...current, id]);
  };

  return (
    <div className="editor-dialog-backdrop" role="presentation" onClick={onClose}>
      <div className="editor-dialog" role="dialog" aria-modal="true" onClick={(event) => event.stopPropagation()}>
        <div className="editor-dialog-header">
          <h3>Merge into current note</h3>
          <button onClick={onClose} aria-label="Close"><Icon name="close" size={16} /></button>
        </div>
        <div className="editor-dialog-body">
          <div className="editor-dialog-target">
            Target: <strong>{target.title || target.id}</strong>
          </div>
          <input
            className="editor-dialog-search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Search notes to merge..."
            autoFocus
          />
          <div className="editor-merge-list">
            {candidates.map((note) => (
              <label key={note.id} className="editor-merge-row">
                <input
                  type="checkbox"
                  checked={selected.includes(note.id)}
                  onChange={() => toggle(note.id)}
                />
                <span className="editor-merge-copy">
                  <strong>{note.title || note.id}</strong>
                  <small>{note.summary || note.body.slice(0, 120)}</small>
                </span>
              </label>
            ))}
          </div>
        </div>
        <div className="editor-dialog-actions">
          <button className="picker-btn picker-btn-secondary" onClick={onClose}>Cancel</button>
          <button className="picker-btn picker-btn-primary" disabled={selected.length === 0} onClick={() => onMerge(selected)}>
            Merge {selected.length || ''}
          </button>
        </div>
      </div>
    </div>
  );
}

function SplitDialog({
  body,
  defaultOffset,
  onClose,
  onSplit,
}: {
  body: string;
  defaultOffset: number;
  onClose: () => void;
  onSplit: (splitAt: number, secondTitle?: string) => void;
}) {
  const [offset, setOffset] = useState(String(defaultOffset));
  const [secondTitle, setSecondTitle] = useState('');
  const splitAt = Math.max(0, Math.min(body.length, Number.parseInt(offset, 10) || 0));
  const first = body.slice(0, splitAt).trimEnd();
  const second = body.slice(splitAt).trimStart();

  return (
    <div className="editor-dialog-backdrop" role="presentation" onClick={onClose}>
      <div className="editor-dialog editor-split-dialog" role="dialog" aria-modal="true" onClick={(event) => event.stopPropagation()}>
        <div className="editor-dialog-header">
          <h3>Split note</h3>
          <button onClick={onClose} aria-label="Close"><Icon name="close" size={16} /></button>
        </div>
        <div className="editor-dialog-body">
          <label className="editor-dialog-field">
            <span>Character offset</span>
            <input value={offset} onChange={(event) => setOffset(event.target.value)} inputMode="numeric" autoFocus />
          </label>
          <label className="editor-dialog-field">
            <span>Second note title</span>
            <input value={secondTitle} onChange={(event) => setSecondTitle(event.target.value)} placeholder="Optional" />
          </label>
          <div className="editor-split-preview">
            <div>
              <strong>First note</strong>
              <pre>{first || '(empty)'}</pre>
            </div>
            <div>
              <strong>Second note</strong>
              <pre>{second || '(empty)'}</pre>
            </div>
          </div>
        </div>
        <div className="editor-dialog-actions">
          <button className="picker-btn picker-btn-secondary" onClick={onClose}>Cancel</button>
          <button className="picker-btn picker-btn-primary" disabled={!second.trim()} onClick={() => onSplit(splitAt, secondTitle.trim() || undefined)}>
            Split note
          </button>
        </div>
      </div>
    </div>
  );
}

// PIN-locked notes (privacy-security.md "PIN-Locked Notes"): shown instead of the summary/body
// editors while the note is locked and the session hasn't decrypted it. Unlocking here is the
// same shared modal used everywhere else (Editor's own load effect re-fetches the note once the
// session flips to unlocked, so there's nothing else for this component to do after the click).
function PinLockedPlaceholder() {
  const hint = usePinLockStore((s) => s.status?.hint);
  const requestUnlock = usePinLockStore((s) => s.requestUnlock);
  const [busy, setBusy] = useState(false);

  const unlock = async () => {
    setBusy(true);
    try {
      await requestUnlock();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="editor-body-wrap editor-pinlock-placeholder">
      <Icon name="lock" size={28} />
      <p>This note's summary and body are PIN-locked.</p>
      {hint && <p className="editor-pinlock-hint">Hint: {hint}</p>}
      <button type="button" onClick={unlock} disabled={busy}>
        {busy ? 'Unlocking…' : 'Unlock'}
      </button>
    </div>
  );
}

function BodyStats({ count, visible }: { count: number | null; visible: boolean }) {
  if (!visible || count === null) return null;
  const cls = count > 8000 ? ' warning' : count > 6500 ? ' caution' : '';
  return (
    <span className={`editor-body-stats${cls}`}>
      {count.toLocaleString()} chars
    </span>
  );
}


function formatRelativeTime(value: string) {
  const timestamp = new Date(value).getTime();
  if (Number.isNaN(timestamp)) return value;
  const seconds = Math.max(0, Math.round((Date.now() - timestamp) / 1000));
  if (seconds < 60) return 'just now';
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 48) return `${hours}h ago`;
  return `${Math.round(hours / 24)}d ago`;
}
