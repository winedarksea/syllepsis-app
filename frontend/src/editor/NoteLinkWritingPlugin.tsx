// Edit mode's note-link writing aids, inside the Lexical composer:
// - ⌘/Ctrl+K with the caret in the body (and the toolbar's "Link to existing note") opens the note lookup
//   at that caret instead of leaving the draft for the Search view;
// - the toolbar's "New linked note" starts one from that caret (useNewLinkedNote);
// - pasting exactly one copied note link (`[Title](syllepsis://note/…)`, Search's "Copy link")
//   inserts it as a link, where pasted markdown would otherwise stay literal text.

import type { Transformer } from '@lexical/markdown';
import { useEffect } from 'react';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import {
  $getSelection, $isRangeSelection, COMMAND_PRIORITY_LOW, PASTE_COMMAND,
} from 'lexical';
import { APP_SHORTCUTS, useAppShortcut } from '../lib/appShortcuts';
import {
  $insertNoteLinkAtSelection, lexicalLinkInsertionTarget, liveCaretLinkInsertionTarget, NEW_LINKED_NOTE_COMMAND,
  OPEN_NOTE_LOOKUP_COMMAND, parseSingleNoteLinkMarkdown, type NoteLinkInsertionTarget,
} from './noteLinkInsertion';
import { $captureLexicalDraftPassageTarget } from './lexicalDraftPassageTarget';
import { useQuickLookupLauncher } from './QuickLookupLauncher';

const PLAIN_TEXT_CLIPBOARD_TYPE = 'text/plain';
const HTML_CLIPBOARD_TYPE = 'text/html';

export function NoteLinkWritingPlugin({ noteId, onNewLinkedNote, transformers, canRewriteDraft }: {
  noteId: string;
  onNewLinkedNote: (linkTarget: NoteLinkInsertionTarget) => void;
  /** The note's markdown transformers: a passage put into the draft is parsed with them. */
  transformers: Transformer[];
  /** False for a PIN- or lifecycle-locked draft, which "Compare with draft" must not rewrite. */
  canRewriteDraft: boolean;
}) {
  const [editor] = useLexicalComposerContext();
  const { openQuickLookup, quickLookupElement } = useQuickLookupLauncher(noteId);

  useEffect(() => editor.registerCommand(OPEN_NOTE_LOOKUP_COMMAND, () => {
    // Command listeners run inside an update, so this is the caret the command was raised at.
    const selection = $getSelection();
    const writable = $isRangeSelection(selection) && editor.isEditable();
    openQuickLookup(
      writable ? lexicalLinkInsertionTarget(editor, selection) : null,
      writable && canRewriteDraft ? $captureLexicalDraftPassageTarget(editor, selection, transformers) : null,
    );
    return true;
  }, COMMAND_PRIORITY_LOW), [editor, openQuickLookup, canRewriteDraft, transformers]);

  useEffect(() => editor.registerCommand(NEW_LINKED_NOTE_COMMAND, () => {
    const selection = $getSelection();
    if ($isRangeSelection(selection) && editor.isEditable()) onNewLinkedNote(liveCaretLinkInsertionTarget(editor, selection));
    return true;
  }, COMMAND_PRIORITY_LOW), [editor, onNewLinkedNote]);

  useEffect(() => editor.registerCommand(PASTE_COMMAND, (event) => {
    if (!(event instanceof ClipboardEvent) || !event.clipboardData) return false;
    // Rich clipboard content (from a web page, another note) keeps Lexical's own paste.
    if (event.clipboardData.types.includes(HTML_CLIPBOARD_TYPE)) return false;
    const pastedLink = parseSingleNoteLinkMarkdown(event.clipboardData.getData(PLAIN_TEXT_CLIPBOARD_TYPE));
    const selection = $getSelection();
    if (!pastedLink || !$isRangeSelection(selection)) return false;
    event.preventDefault();
    // A paste over selected text replaces it, as any paste does.
    selection.removeText();
    $insertNoteLinkAtSelection(selection, pastedLink);
    return true;
  }, COMMAND_PRIORITY_LOW), [editor]);

  useAppShortcut({
    ...APP_SHORTCUTS.openSearch,
    id: 'link-to-note',
    label: 'Link to a note',
    handler: () => { editor.dispatchCommand(OPEN_NOTE_LOOKUP_COMMAND, undefined); },
    // Only from the body: elsewhere in the editor ⌘K still opens Search.
    when: (event) => event.target instanceof Node && !!editor.getRootElement()?.contains(event.target),
  });

  return quickLookupElement;
}
