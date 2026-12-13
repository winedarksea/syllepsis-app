// Writing note links into the body: a titled `[Title](syllepsis://note/<id>)` link at the caret,
// for the `@` completion, the ⌘K lookup and a pasted link. Edit mode inserts a Lexical LinkNode
// (exported as that markdown); Source mode types the markdown into the textarea.
//
// The lookup takes focus away from the body, so the caret is captured before it opens and put
// back afterwards (NoteLinkInsertionTarget). A captured caret whose text has since gone is never
// replaced by a guess: the insert is refused and the caller says so.

import { $createLinkNode } from '@lexical/link';
import {
  $createTextNode, $getNodeByKey, $setSelection, createCommand,
  type LexicalCommand, type LexicalEditor, type RangeSelection,
} from 'lexical';
import { buildNoteLinkUrl, noteLinkMarkdown, parseNoteLinkUrl } from '../lib/noteLinks';

/** Opens the note lookup at the current caret (⌘K in the body, the toolbar's "Link to a note"). */
export const OPEN_NOTE_LOOKUP_COMMAND: LexicalCommand<void> = createCommand('OPEN_NOTE_LOOKUP');

export interface NoteLinkToInsert {
  linkText: string;
  noteId: string;
  headingSlug?: string | null;
}

export interface NoteLinkInsertionTarget {
  /** Focuses the body with the caret where it was when the target was captured. */
  restoreCaret: () => void;
  /** Inserts the link at the captured caret (after the selection, which is kept) and leaves the
   * caret just after the link. False when the captured caret no longer exists; nothing changes. */
  insertNoteLink: (link: NoteLinkToInsert) => boolean;
}

/** Inserts the link at `selection` (collapsed to its end first: selected text is never replaced)
 * and moves the caret just past it, so typing continues outside the link. */
export function $insertNoteLinkAtSelection(selection: RangeSelection, link: NoteLinkToInsert): void {
  if (!selection.isCollapsed()) {
    const end = selection.isBackward() ? selection.anchor : selection.focus;
    selection.anchor.set(end.key, end.offset, end.type);
    selection.focus.set(end.key, end.offset, end.type);
  }
  const linkNode = $createLinkNode(buildNoteLinkUrl(link.noteId, link.headingSlug));
  linkNode.append($createTextNode(link.linkText));
  selection.insertNodes([linkNode]);
  linkNode.selectNext(0, 0);
}

function $selectionStillPointsAtLiveNodes(selection: RangeSelection): boolean {
  return $getNodeByKey(selection.anchor.key) !== null && $getNodeByKey(selection.focus.key) !== null;
}

/** A target at `caret` (a selection read from `editor`; it is cloned, never kept live). */
export function lexicalLinkInsertionTarget(editor: LexicalEditor, caret: RangeSelection): NoteLinkInsertionTarget {
  const captured = caret.clone();
  return {
    restoreCaret: () => {
      editor.update(() => {
        if ($selectionStillPointsAtLiveNodes(captured)) $setSelection(captured.clone());
      });
      editor.focus();
    },
    insertNoteLink: (link) => {
      let inserted = false;
      // Discrete: the save path reads the body right after, so the link must be committed now.
      editor.update(() => {
        if (!$selectionStillPointsAtLiveNodes(captured)) return;
        const selection = captured.clone();
        $setSelection(selection);
        $insertNoteLinkAtSelection(selection, link);
        inserted = true;
      }, { discrete: true });
      if (inserted) editor.focus();
      return inserted;
    },
  };
}

/** Captures a Source-mode textarea's selection. Inserting types the link's markdown through the
 * browser's own editing command, so the textarea's change handler (dirty marking, locked-note
 * drafts) and its undo stack see an ordinary edit. */
export function captureTextareaLinkInsertionTarget(textarea: HTMLTextAreaElement): NoteLinkInsertionTarget {
  const capturedStart = textarea.selectionStart;
  const capturedEnd = textarea.selectionEnd;
  const capturedValue = textarea.value;
  const restoreCaret = () => {
    textarea.focus();
    textarea.setSelectionRange(capturedStart, capturedEnd);
  };
  return {
    restoreCaret,
    insertNoteLink: (link) => {
      if (!textarea.isConnected || textarea.value !== capturedValue) return false;
      textarea.focus();
      textarea.setSelectionRange(capturedEnd, capturedEnd);
      return document.execCommand('insertText', false, noteLinkMarkdown(link.linkText, link.noteId, link.headingSlug));
    },
  };
}

// One whole `[text](syllepsis://note/…)` (or `<…>` destination) and nothing else: what Copy link
// puts on the clipboard. Text with more around it pastes as text, as before.
const SINGLE_NOTE_LINK_MARKDOWN_PATTERN = /^\[((?:\\.|[^\\\]])*)\]\((?:<((?:\\.|[^\\>])*)>|([^\s()<>]+))\)$/;
const MARKDOWN_BACKSLASH_ESCAPE = /\\(.)/g;

/** The link in `text` when it is exactly one note link's markdown, else null. */
export function parseSingleNoteLinkMarkdown(text: string): NoteLinkToInsert | null {
  const match = SINGLE_NOTE_LINK_MARKDOWN_PATTERN.exec(text.trim());
  if (!match) return null;
  const destination = match[2] !== undefined ? match[2].replace(MARKDOWN_BACKSLASH_ESCAPE, '$1') : match[3];
  const parsed = parseNoteLinkUrl(destination);
  if (!parsed) return null;
  const linkText = match[1].replace(MARKDOWN_BACKSLASH_ESCAPE, '$1');
  return { linkText, noteId: parsed.noteRef, headingSlug: parsed.headingSlug };
}
