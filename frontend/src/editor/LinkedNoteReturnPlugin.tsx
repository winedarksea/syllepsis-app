// Back in a note after "New linked note": the link takes the new note's title, and the caret goes
// just after it, so the sentence it interrupted can be finished. See linkedNoteReturns.

import { useEffect } from 'react';
import { $isLinkNode, type LinkNode } from '@lexical/link';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { $createTextNode, $getRoot } from 'lexical';
import { api } from '../lib/api';
import { parseNoteLinkUrl, ulidTail } from '../lib/noteLinks';
import { noteLinkText } from '../lib/noteLinkText';
import { UNTITLED_DISPLAY_TITLE } from '../lib/utils';
import { forgetNewLinkedNote, NEW_LINKED_NOTE_LINK_TEXT, newLinkedNoteOf } from './linkedNoteReturns';

function $findLinkToNote(linkedNoteId: string): LinkNode | null {
  for (const textNode of $getRoot().getAllTextNodes()) {
    const parent = textNode.getParent();
    if (!$isLinkNode(parent)) continue;
    const target = parseNoteLinkUrl(parent.getURL());
    // The id's readable part changes once the note is titled; its ulid does not.
    if (target && ulidTail(target.noteRef) === ulidTail(linkedNoteId)) return parent;
  }
  return null;
}

/** What a link to the note is called (never a PIN-locked note's title); null when it has no words
 * yet, or cannot be read (deleted). */
async function nameOfLinkedNote(linkedNoteId: string): Promise<string | null> {
  try {
    const note = await api.getNote(linkedNoteId);
    const linkText = noteLinkText({ title: note.title, firstLine: note.body, summary: note.summary, pinLocked: note.pin_locked });
    return linkText === UNTITLED_DISPLAY_TITLE ? null : linkText;
  } catch {
    return null;
  }
}

export function LinkedNoteReturnPlugin({ noteId, returnedWithBack }: {
  noteId: string;
  /** The writer came here with Back, so the place they left is theirs to return to. */
  returnedWithBack: boolean;
}) {
  const [editor] = useLexicalComposerContext();

  useEffect(() => {
    const linkedNoteId = newLinkedNoteOf(noteId);
    if (linkedNoteId === null) return undefined;
    let cancelled = false;
    void nameOfLinkedNote(linkedNoteId).then((linkedNoteName) => {
      if (cancelled) return;
      forgetNewLinkedNote(noteId, linkedNoteId);
      // Already writing or using a field here: the caret stays where they put it.
      const placeCaret = returnedWithBack && (document.activeElement === null || document.activeElement === document.body);
      let linkKey: string | null = null;
      editor.update(() => {
        const link = $findLinkToNote(linkedNoteId);
        if (!link) return;
        linkKey = link.getKey();
        // Text the writer gave the link themselves is kept.
        if (linkedNoteName && link.getTextContent() === NEW_LINKED_NOTE_LINK_TEXT) {
          // In one splice: a link left without children, even for a moment, removes itself.
          link.splice(0, link.getChildrenSize(), [$createTextNode(linkedNoteName)]);
        }
        if (placeCaret) link.selectNext(0, 0);
      }, { discrete: true });
      if (linkKey === null || !placeCaret) return;
      editor.focus();
      editor.getElementByKey(linkKey)?.scrollIntoView?.({ block: 'nearest' });
    });
    return () => { cancelled = true; };
  }, [editor, noteId, returnedWithBack]);

  return null;
}
