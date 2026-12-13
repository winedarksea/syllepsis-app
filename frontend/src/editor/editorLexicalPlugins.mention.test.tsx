import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useEffect } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LexicalComposer } from '@lexical/react/LexicalComposer';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { LinkNode } from '@lexical/link';
import { $createParagraphNode, $createTextNode, $getRoot, type LexicalEditor } from 'lexical';
import type { NoteTitleEntry } from '../types';
import { AutocompletePlugin } from './editorLexicalPlugins';
import { $exportNoteMarkdown, noteMarkdownTransformers } from './noteMarkdown';

vi.mock('../lib/api', () => ({ api: { locationLookup: vi.fn(async () => []) } }));

const editorHolder = vi.hoisted(() => ({ editor: null as LexicalEditor | null }));

function EditorHandleCapture() {
  const [editor] = useLexicalComposerContext();
  useEffect(() => { editorHolder.editor = editor; }, [editor]);
  return null;
}

const NOTES: NoteTitleEntry[] = [
  { id: 'sound-response-method-01jf0002', title: 'Response method', summary: '', body_first_line: '', classification_kind: 'procedure' },
  { id: 'sound-untitled-01jf0006', title: '', summary: '', body_first_line: 'Maybe repeat the low-pass condition?', classification_kind: 'idea' },
  { id: 'sound-untitled-summary-01jf0007', title: '', summary: 'Pump calibration notes', body_first_line: '- pump check', classification_kind: 'idea' },
  { id: 'sound-locked-01jf0008', title: 'Q3 layoff plan', summary: '', body_first_line: '', classification_kind: 'idea', pin_locked: true },
];

function renderWithText(textBeforeCaret: string) {
  render(
    <LexicalComposer initialConfig={{ namespace: 'mention-test', nodes: [LinkNode], onError: (error: Error) => { throw error; } }}>
      <AutocompletePlugin categories={[]} notes={NOTES} requestNotes={() => {}} />
      <EditorHandleCapture />
    </LexicalComposer>,
  );
  const editor = editorHolder.editor!;
  return act(async () => {
    editor.update(() => {
      const text = $createTextNode(textBeforeCaret);
      $getRoot().clear().append($createParagraphNode().append(text));
      text.select(textBeforeCaret.length, textBeforeCaret.length);
    });
  });
}

function exportedMarkdown(): string {
  return editorHolder.editor!.getEditorState().read(() => $exportNoteMarkdown(noteMarkdownTransformers([])));
}

afterEach(() => {
  cleanup();
  editorHolder.editor = null;
});

describe('@note completion', () => {
  it('replaces the typed @token with a titled note link', async () => {
    await renderWithText('See @resp');
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Response method' })); });
    expect(exportedMarkdown()).toBe('See [Response method](syllepsis://note/sound-response-method-01jf0002)');
  });

  it('titles an untitled note by its first line, as list rows do', async () => {
    await renderWithText('@untitled');
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Maybe repeat the low-pass condition?' })); });
    expect(exportedMarkdown()).toBe('[Maybe repeat the low-pass condition?](syllepsis://note/sound-untitled-01jf0006)');
  });

  it('labels an untitled note by its first line before its summary, as ⌘K and Copy link do', async () => {
    await renderWithText('@summary');
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'pump check' })); });
    expect(exportedMarkdown()).toBe('[pump check](syllepsis://note/sound-untitled-summary-01jf0007)');
  });

  it('never writes a PIN-locked note\'s title into the body', async () => {
    await renderWithText('@locked');
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Q3 layoff plan' })); });
    expect(exportedMarkdown()).toBe('[Locked note](syllepsis://note/sound-locked-01jf0008)');
  });
});
