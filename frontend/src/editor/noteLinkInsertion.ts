// Writing note links into the body: a titled `[Title](syllepsis://note/<id>)` link at the caret,
// for the `@` completion, the ⌘K lookup and a pasted link. Edit mode inserts a Lexical LinkNode
// (exported as that markdown); Source mode types the markdown into the textarea.
//
// The lookup takes focus away from the body, so the caret is captured before it opens and put
// back afterwards (NoteLinkInsertionTarget). A captured caret whose text has since gone is never
// replaced by a guess: the insert is refused and the caller says so.

import { $createLinkNode, type LinkNode } from '@lexical/link';
import {
  $createTextNode, $getNodeByKey, $getSelection, $isRangeSelection, $isTextNode, $setSelection, createCommand,
  type LexicalCommand, type LexicalEditor, type RangeSelection,
} from 'lexical';
import { buildNoteLinkUrl, noteLinkMarkdown, parseNoteLinkUrl } from '../lib/noteLinks';

/** Opens the note lookup at the current caret (⌘K in the body, the toolbar's "Link to existing note"). */
export const OPEN_NOTE_LOOKUP_COMMAND: LexicalCommand<void> = createCommand('OPEN_NOTE_LOOKUP');

/** Starts a new note linked from the current caret (the toolbar's "New linked note"). */
export const NEW_LINKED_NOTE_COMMAND: LexicalCommand<void> = createCommand('NEW_LINKED_NOTE');

export interface NoteLinkToInsert {
  linkText: string;
  noteId: string;
  headingSlug?: string | null;
  /** Put a space first when the caret is right after a word. */
  separateFromWordBefore?: boolean;
}

export interface NoteLinkInsertionTarget {
  /** Focuses the body with the caret where it was when the target was captured. */
  restoreCaret: () => void;
  /** Inserts the link at the captured caret (after the selection, which is kept) and leaves the
   * caret just after the link. False when the captured caret no longer exists; nothing changes. */
  insertNoteLink: (link: NoteLinkToInsert) => boolean;
}

function $characterBefore({ anchor }: RangeSelection): string {
  const node = anchor.getNode();
  if ($isTextNode(node) && anchor.offset > 0) return node.getTextContent().charAt(anchor.offset - 1);
  const previous = $isTextNode(node)
    ? node.getPreviousSibling()
    : anchor.offset > 0 ? node.getChildAtIndex(anchor.offset - 1) : null;
  return previous?.getTextContent().slice(-1) ?? '';
}

/** Inserts the link at `selection` (collapsed to its end first: selected text is never replaced)
 * and moves the caret just past it, so typing continues outside the link. Returns the link. */
export function $insertNoteLinkAtSelection(selection: RangeSelection, link: NoteLinkToInsert): LinkNode {
  if (!selection.isCollapsed()) {
    const end = selection.isBackward() ? selection.anchor : selection.focus;
    selection.anchor.set(end.key, end.offset, end.type);
    selection.focus.set(end.key, end.offset, end.type);
  }
  if (link.separateFromWordBefore && /\S/.test($characterBefore(selection))) selection.insertText(' ');
  const linkNode = $createLinkNode(buildNoteLinkUrl(link.noteId, link.headingSlug));
  linkNode.append($createTextNode(link.linkText));
  selection.insertNodes([linkNode]);
  linkNode.selectNext(0, 0);
  return linkNode;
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
      let insertedLinkKey: string | null = null;
      // Discrete: the save path reads the body right after, so the link must be committed now.
      editor.update(() => {
        if (!$selectionStillPointsAtLiveNodes(captured)) return;
        const selection = captured.clone();
        $setSelection(selection);
        insertedLinkKey = $insertNoteLinkAtSelection(selection, link).getKey();
      }, { discrete: true });
      if (insertedLinkKey === null) return false;
      editor.focus();
      // A link that wrapped below the fold: show it, and let Back return to a place that does.
      editor.getElementByKey(insertedLinkKey)?.scrollIntoView?.({ block: 'nearest' });
      return true;
    },
  };
}

/** Like `lexicalLinkInsertionTarget`, for a body that keeps the focus while the caller works: the
 * link goes to wherever the caret is by then. Refused once the editor is gone (the writer left). */
export function liveCaretLinkInsertionTarget(editor: LexicalEditor, caret: RangeSelection): NoteLinkInsertionTarget {
  const capturedTarget = lexicalLinkInsertionTarget(editor, caret);
  const editorIsOnScreen = () => editor.getRootElement()?.isConnected === true;
  return {
    restoreCaret: () => { if (editorIsOnScreen()) editor.focus(); },
    insertNoteLink: (link) => {
      if (!editorIsOnScreen()) return false;
      const liveCaret = editor.getEditorState().read(() => {
        const selection = $getSelection();
        return $isRangeSelection(selection) ? selection.clone() : null;
      });
      return (liveCaret ? lexicalLinkInsertionTarget(editor, liveCaret) : capturedTarget).insertNoteLink(link);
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
