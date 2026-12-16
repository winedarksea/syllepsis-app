import { act, cleanup, render, waitFor } from '@testing-library/react';
import { $createLinkNode, LinkNode } from '@lexical/link';
import { LexicalComposer } from '@lexical/react/LexicalComposer';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { ContentEditable } from '@lexical/react/LexicalContentEditable';
import { LexicalErrorBoundary } from '@lexical/react/LexicalErrorBoundary';
import { RichTextPlugin } from '@lexical/react/LexicalRichTextPlugin';
import { $createParagraphNode, $createTextNode, $getRoot, $getSelection, $isRangeSelection, type LexicalEditor } from 'lexical';
import { useEffect } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => ({ getNote: vi.fn() }));
vi.mock('../lib/api', () => ({ api }));

import { collectableNote } from '../collected/collectedNotesTestFixtures';
import { buildNoteLinkUrl } from '../lib/noteLinks';
import { LinkedNoteReturnPlugin } from './LinkedNoteReturnPlugin';
import { NEW_LINKED_NOTE_LINK_TEXT, newLinkedNoteOf, rememberNewLinkedNote } from './linkedNoteReturns';

// jsdom has no layout, and Lexical scrolls the caret into view as it moves it.
if (!('getBoundingClientRect' in Range.prototype)) {
  Object.defineProperty(Range.prototype, 'getBoundingClientRect', { value: () => new DOMRect() });
}

const PARENT_ID = 'note-parent';
const CHILD_ID = 'note-child';
const SENTENCE_START = 'It shrinks, see ';
let lexicalEditor: LexicalEditor;

function CaptureEditor() {
  const [editor] = useLexicalComposerContext();
  useEffect(() => { lexicalEditor = editor; }, [editor]);
  return null;
}

/** The parent as it looks on the way back: a sentence that ends in a link to the new note. */
function renderParent({ linkText = NEW_LINKED_NOTE_LINK_TEXT, returnedWithBack = true } = {}) {
  render(
    <LexicalComposer
      initialConfig={{
        namespace: 'linked-note-return', nodes: [LinkNode], onError: (error) => { throw error; },
        editorState: () => {
          const link = $createLinkNode(buildNoteLinkUrl(CHILD_ID, null)).append($createTextNode(linkText));
          $getRoot().append($createParagraphNode().append($createTextNode(SENTENCE_START), link));
        },
      }}
    >
      <CaptureEditor />
      <RichTextPlugin contentEditable={<ContentEditable />} placeholder={null} ErrorBoundary={LexicalErrorBoundary} />
      <LinkedNoteReturnPlugin noteId={PARENT_ID} returnedWithBack={returnedWithBack} />
    </LexicalComposer>,
  );
}

const bodyText = () => lexicalEditor.getEditorState().read(() => $getRoot().getTextContent());
const settled = () => waitFor(() => expect(newLinkedNoteOf(PARENT_ID)).toBeNull());

describe('LinkedNoteReturnPlugin', () => {
  beforeEach(() => rememberNewLinkedNote(PARENT_ID, CHILD_ID));
  afterEach(() => {
    cleanup();
    vi.resetAllMocks();
  });

  it('names the link after the new note and lets the sentence be finished after it', async () => {
    api.getNote.mockResolvedValue(collectableNote(CHILD_ID, '', { body: 'Raw numbers by trial' }));
    renderParent();
    await settled();
    expect(bodyText()).toBe(`${SENTENCE_START}Raw numbers by trial`);
    await act(async () => lexicalEditor.update(() => {
      const selection = $getSelection();
      if ($isRangeSelection(selection)) selection.insertText(' for both.');
    }));
    expect(bodyText()).toBe(`${SENTENCE_START}Raw numbers by trial for both.`);
    const linkText = document.querySelector('a')?.textContent;
    expect(linkText).toBe('Raw numbers by trial');
  });

  it('keeps link text the writer gave it', async () => {
    api.getNote.mockResolvedValue(collectableNote(CHILD_ID, 'Raw numbers'));
    renderParent({ linkText: 'the table' });
    await settled();
    expect(bodyText()).toBe(`${SENTENCE_START}the table`);
  });

  it('never copies the title of a note that was PIN-locked meanwhile', async () => {
    api.getNote.mockResolvedValue(collectableNote(CHILD_ID, 'Salary plan', { pin_locked: true }));
    renderParent();
    await settled();
    expect(bodyText()).toBe(`${SENTENCE_START}Locked note`);
  });

  it('keeps the stand-in text when the new note cannot be read', async () => {
    api.getNote.mockRejectedValue(new Error('gone'));
    renderParent();
    await settled();
    expect(bodyText()).toBe(`${SENTENCE_START}${NEW_LINKED_NOTE_LINK_TEXT}`);
  });

  it('does not take the caret when the note was opened some other way', async () => {
    api.getNote.mockResolvedValue(collectableNote(CHILD_ID, 'Raw numbers'));
    renderParent({ returnedWithBack: false });
    await settled();
    expect(bodyText()).toBe(`${SENTENCE_START}Raw numbers`);
    expect(lexicalEditor.getEditorState().read(() => $getSelection())).toBeNull();
  });
});
