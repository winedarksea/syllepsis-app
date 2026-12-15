import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  $createTextNode, $getRoot, $getSelection, $isRangeSelection, $isTextNode, type ElementNode, type RangeSelection,
} from 'lexical';
import { $importNoteMarkdown, noteMarkdownTransformers } from './noteMarkdown';
import { createNoteEditor, exportEditor } from './noteMarkdownTestHelpers';
import {
  captureTextareaLinkInsertionTarget, lexicalLinkInsertionTarget, parseSingleNoteLinkMarkdown,
} from './noteLinkInsertion';

const transformers = noteMarkdownTransformers([]);

/** An editor holding `markdown` with the caret `caretOffset` characters into its first text node. */
function editorWithCaret(markdown: string, caretOffset: number) {
  const editor = createNoteEditor();
  let caret: RangeSelection | null = null;
  editor.update(() => {
    $importNoteMarkdown(markdown, transformers);
    const firstText = $getRoot().getAllTextNodes()[0];
    firstText.select(caretOffset, caretOffset);
    const selection = $getSelection();
    if ($isRangeSelection(selection)) caret = selection.clone();
  }, { discrete: true });
  if (!caret) throw new Error('no caret');
  return { editor, caret: caret as RangeSelection };
}

describe('lexicalLinkInsertionTarget', () => {
  it('inserts a titled note link at the captured caret and typing continues after it', () => {
    const { editor, caret } = editorWithCaret('See for details.', 'See '.length);
    const target = lexicalLinkInsertionTarget(editor, caret);
    // The caret moved while the lookup was open (focus went to the lookup's input).
    editor.update(() => $getRoot().selectEnd(), { discrete: true });

    expect(target.insertNoteLink({ linkText: 'Response method', noteId: 'note-response-01ab', headingSlug: 'pointing' })).toBe(true);
    editor.update(() => {
      const selection = $getSelection();
      if ($isRangeSelection(selection)) selection.insertText('the ');
    }, { discrete: true });

    expect(exportEditor(editor)).toBe(
      'See [Response method](syllepsis://note/note-response-01ab#pointing)the for details.',
    );
  });

  it('inserts after a selection instead of replacing the selected text', () => {
    const editor = createNoteEditor();
    let caret: RangeSelection | null = null;
    editor.update(() => {
      $importNoteMarkdown('Keep this text.', transformers);
      const text = $getRoot().getAllTextNodes()[0];
      text.select(0, 'Keep this'.length);
      caret = ($getSelection() as RangeSelection).clone();
    }, { discrete: true });
    lexicalLinkInsertionTarget(editor, caret!).insertNoteLink({ linkText: 'Other', noteId: 'n-1' });
    expect(exportEditor(editor)).toBe('Keep this[Other](syllepsis://note/n-1) text.');
  });

  it('refuses to insert when the captured caret text is gone, changing nothing', () => {
    const { editor, caret } = editorWithCaret('Short draft.', 2);
    const target = lexicalLinkInsertionTarget(editor, caret);
    editor.update(() => {
      const paragraph = $getRoot().getFirstChildOrThrow<ElementNode>();
      paragraph.getChildren().forEach((child) => child.remove());
      paragraph.append($createTextNode('Rewritten elsewhere.'));
    }, { discrete: true });

    expect(target.insertNoteLink({ linkText: 'Other', noteId: 'n-1' })).toBe(false);
    expect(exportEditor(editor)).toBe('Rewritten elsewhere.');
  });

  it('puts the caret back where it was captured', () => {
    const { editor, caret } = editorWithCaret('Back to writing.', 'Back'.length);
    const target = lexicalLinkInsertionTarget(editor, caret);
    editor.update(() => $getRoot().selectStart(), { discrete: true });
    target.restoreCaret();
    // restoreCaret's update is not discrete; flush it with a read after a discrete no-op.
    editor.update(() => {}, { discrete: true });
    editor.getEditorState().read(() => {
      const selection = $getSelection();
      expect($isRangeSelection(selection) && selection.anchor.offset).toBe('Back'.length);
      expect($isRangeSelection(selection) && $isTextNode(selection.anchor.getNode())).toBe(true);
    });
  });
});

describe('captureTextareaLinkInsertionTarget', () => {
  afterEach(() => vi.restoreAllMocks());

  function textareaWith(value: string, selectionStart: number, selectionEnd = selectionStart) {
    const textarea = document.createElement('textarea');
    textarea.value = value;
    document.body.append(textarea);
    textarea.setSelectionRange(selectionStart, selectionEnd);
    return textarea;
  }

  it('types the link markdown at the end of the captured selection', () => {
    const textarea = textareaWith('See for details.', 'See '.length);
    const target = captureTextareaLinkInsertionTarget(textarea);
    textarea.setSelectionRange(0, 0);
    const execCommand = vi.fn((_command: string, _showUi: boolean, text: string) => {
      textarea.setRangeText(text, textarea.selectionStart, textarea.selectionEnd, 'end');
      return true;
    });
    Object.defineProperty(document, 'execCommand', { value: execCommand, configurable: true });

    expect(target.insertNoteLink({ linkText: 'Response method', noteId: 'note-1' })).toBe(true);
    expect(execCommand).toHaveBeenCalledWith('insertText', false, '[Response method](syllepsis://note/note-1)');
    expect(textarea.value).toBe('See [Response method](syllepsis://note/note-1)for details.');
    textarea.remove();
  });

  it('refuses when the text changed since the lookup opened', () => {
    const textarea = textareaWith('Draft', 5);
    const target = captureTextareaLinkInsertionTarget(textarea);
    textarea.value = 'Draft rewritten by a reload';
    expect(target.insertNoteLink({ linkText: 'X', noteId: 'n' })).toBe(false);
    textarea.remove();
  });
});

describe('parseSingleNoteLinkMarkdown', () => {
  it('reads one copied note link, unescaping its text and keeping the heading', () => {
    expect(parseSingleNoteLinkMarkdown('[Journal › Trial \\[17\\]](syllepsis://note/journal-01ab#trial-17)\n')).toEqual({
      linkText: 'Journal › Trial [17]', noteId: 'journal-01ab', headingSlug: 'trial-17',
    });
    expect(parseSingleNoteLinkMarkdown('[The \\` mark](syllepsis://note/n)')).toMatchObject({ linkText: 'The ` mark' });
    expect(parseSingleNoteLinkMarkdown('[Odd](<syllepsis://note/my note (1)>)')).toEqual({
      linkText: 'Odd', noteId: 'my note (1)', headingSlug: null,
    });
  });

  it('leaves anything else to the normal paste', () => {
    expect(parseSingleNoteLinkMarkdown('See [A](syllepsis://note/a) too')).toBeNull();
    expect(parseSingleNoteLinkMarkdown('[Web](https://example.com)')).toBeNull();
    expect(parseSingleNoteLinkMarkdown('[A](syllepsis://note/a) [B](syllepsis://note/b)')).toBeNull();
  });
});
