import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useEffect } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LexicalComposer } from '@lexical/react/LexicalComposer';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { $createParagraphNode, $getRoot, type LexicalEditor } from 'lexical';
import { Toolbar } from './Toolbar';

vi.mock('../lib/api', () => ({
  api: { importAsset: vi.fn(async () => 'assets/unused.png') },
}));

const dialogMocks = vi.hoisted(() => ({ open: vi.fn(async (): Promise<string | null> => null) }));
vi.mock('@tauri-apps/plugin-dialog', () => dialogMocks);

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

// Captures the live Lexical editor so the test can read the document after a toolbar click.
const editorHolder = vi.hoisted(() => ({ editor: null as LexicalEditor | null }));

function EditorHandleCapture() {
  const [editor] = useLexicalComposerContext();
  useEffect(() => {
    editorHolder.editor = editor;
  }, [editor]);
  return null;
}

function renderToolbarWithEditor() {
  return render(
    <LexicalComposer
      initialConfig={{
        namespace: 'toolbar-test',
        onError: (error: Error) => { throw error; },
      }}
    >
      <Toolbar />
      <EditorHandleCapture />
    </LexicalComposer>,
  );
}

afterEach(() => {
  cleanup();
  editorHolder.editor = null;
});

describe('Toolbar Insert > Cloze snippet', () => {
  it('inserts the cloze syntax the parser and ClozeNode understand (||text||)', async () => {
    renderToolbarWithEditor();
    const editor = editorHolder.editor!;

    // Put the caret in an empty paragraph so the snippet has a range selection to insert into.
    // Lexical commits updates asynchronously, so each step is awaited inside act.
    await act(async () => {
      editor.update(() => {
        const paragraph = $createParagraphNode();
        $getRoot().clear().append(paragraph);
        paragraph.select();
      });
    });

    await act(async () => {
      fireEvent.click(screen.getByTitle('Insert syntax token'));
    });
    await act(async () => {
      fireEvent.click(screen.getByTitle('Cloze deletion for flashcards'));
    });

    // Must match the core parser regex (crates/syllepsis-core/src/markdown/dialect.rs, CLOZE_RE)
    // and ClozeNode's `||text|hint||` export format; `{{...}}` is not cloze syntax anywhere.
    const insertedText = editor.getEditorState().read(() => $getRoot().getTextContent());
    expect(insertedText).toBe('||text||');
  });
});

describe('Toolbar Insert image', () => {
  it('appends the image reference when the editor has no cursor (phone back from the picker)', async () => {
    dialogMocks.open.mockResolvedValueOnce('content://media/picker/0/1');
    renderToolbarWithEditor();
    const editor = editorHolder.editor!;
    await act(async () => {
      editor.update(() => {
        const paragraph = $createParagraphNode();
        $getRoot().append(paragraph);
      });
    });

    await act(async () => {
      fireEvent.click(screen.getByTitle('Insert image'));
    });

    const text = editor.getEditorState().read(() => $getRoot().getTextContent());
    expect(text).toContain('![image](assets/unused.png)');
  });
});
