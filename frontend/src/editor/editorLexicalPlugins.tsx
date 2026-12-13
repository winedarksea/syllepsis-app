// Lexical plugins used by the note editor: body initialisation from markdown, find-in-note
// selection, and the #category / @note / date-token autocomplete menu. `@note` writes a titled
// note link (noteLinkInsertion); `waiting:` / `blocked-by:` keep bare ids, which task tracking
// reads. (Cmd/Ctrl+S is an app shortcut registered by Editor, so it also works from the title and
// Details fields.)

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import type { Transformer } from '@lexical/markdown';
import { $createRangeSelection, $getRoot, $getSelection, $isRangeSelection, $setSelection } from 'lexical';
import { api } from '../lib/api';
import { noteLinkText, noteTitleOrFirstLineLabel } from '../lib/noteLinkText';
import type { Category, LookupEntry, NoteTitleEntry } from '../types';
import { $importNoteMarkdown } from './noteMarkdown';
import { $insertNoteLinkAtSelection, type NoteLinkToInsert } from './noteLinkInsertion';
import type { EditorFindMatch } from './find';

export function InitBodyPlugin({ body, transformers }: { body: string; transformers: Transformer[] }) {
  const [editor] = useLexicalComposerContext();
  const initialised = useRef(false);
  useEffect(() => {
    if (initialised.current) return;
    initialised.current = true;
    editor.update(() => {
      $importNoteMarkdown(body, transformers);
    }, { tag: 'init-body' });
  }, [editor, body, transformers]);
  return null;
}

/** The text Edit-mode Find counts in: the text nodes this plugin maps match offsets onto, so a
 * link's URL or markup that is not shown is never counted. */
function $editModeFindText(): string {
  return $getRoot().getAllTextNodes().map((node) => node.getTextContent()).join('');
}

export function LexicalFindPlugin({
  activeMatch,
  enabled,
  navigationRequest,
  reportSearchText,
}: {
  activeMatch: EditorFindMatch | null;
  enabled: boolean;
  navigationRequest: number;
  /** Set while Find is open in Edit mode: called with the text on open and after every update.
   * Null otherwise, so a closed Find costs no walk of the text per keystroke. */
  reportSearchText: ((text: string) => void) | null;
}) {
  const [editor] = useLexicalComposerContext();

  useEffect(() => {
    if (!reportSearchText) return undefined;
    reportSearchText(editor.getEditorState().read($editModeFindText));
    return editor.registerUpdateListener(({ editorState }) => reportSearchText(editorState.read($editModeFindText)));
  }, [editor, reportSearchText]);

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
  /** Replace the typed token with this link instead of completing it as text. */
  noteLink?: NoteLinkToInsert;
}

function noteTitleEntryLabelParts(note: NoteTitleEntry) {
  return { title: note.title, firstLine: note.body_first_line, summary: note.summary };
}

// Hoisted so the editor's per-keystroke update listener doesn't reconstruct this regex literal
// on every text change.
const AUTOCOMPLETE_TOKEN_PATTERN = /(#([\w-]*)|@([\w-]*)|(?:due|start|done|loc|waiting|blocked-by):([\w-]*))$/;

export function AutocompletePlugin({
  categories,
  notes,
  requestNotes,
}: {
  categories: Category[];
  /** Empty until `requestNotes` has loaded them; requested on the first note-naming token. */
  notes: NoteTitleEntry[];
  requestNotes: () => void;
}) {
  const [editor] = useLexicalComposerContext();
  const [token, setToken] = useState('');
  const [locations, setLocations] = useState<LookupEntry[]>([]);

  const wantsLocations = token.startsWith('loc:');
  const wantsNotes = token.startsWith('@') || token.startsWith('waiting:') || token.startsWith('blocked-by:');
  // Both lists are whole-book reads, so they wait for the first token that needs them instead of
  // running on every note open.
  const locationsRequestedRef = useRef(false);
  useEffect(() => {
    if (!wantsLocations || locationsRequestedRef.current) return;
    locationsRequestedRef.current = true;
    api.locationLookup().then(setLocations).catch(() => {
      locationsRequestedRef.current = false;
      setLocations([]);
    });
  }, [wantsLocations]);
  useEffect(() => {
    if (wantsNotes) requestNotes();
  }, [requestNotes, wantsNotes]);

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
        .map((note) => {
          const parts = noteTitleEntryLabelParts(note);
          // The menu may name a locked note (list rows do); the link written into the body may not.
          const linkText = noteLinkText({ ...parts, pinLocked: note.pin_locked });
          return { label: noteTitleOrFirstLineLabel(parts), insert: `@${note.id}`, noteLink: { linkText, noteId: note.id } };
        });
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
        .filter((note) => note.classification_kind === 'todo')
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
      if (!completion.noteLink) {
        selection.insertText(completion.insert.slice(token.length));
        return;
      }
      // The token was read from the caret's own text node, so it ends at the caret there.
      const caret = selection.anchor;
      if (caret.type !== 'text' || caret.offset < token.length) return;
      selection.anchor.set(caret.key, caret.offset - token.length, 'text');
      selection.removeText();
      $insertNoteLinkAtSelection(selection, completion.noteLink);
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
