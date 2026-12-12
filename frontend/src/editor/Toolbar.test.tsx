import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useEffect } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LexicalComposer } from '@lexical/react/LexicalComposer';
import { ContentEditable } from '@lexical/react/LexicalContentEditable';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { LexicalErrorBoundary } from '@lexical/react/LexicalErrorBoundary';
import { RichTextPlugin } from '@lexical/react/LexicalRichTextPlugin';
import { $createParagraphNode, $createTextNode, $getRoot, type LexicalEditor } from 'lexical';
import { Toolbar } from './Toolbar';
import { $isPipeTableNode, PipeTableNode } from './nodes/PipeTableNode';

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

    await act(async () => { fireEvent.click(screen.getByTitle('Insert image')); });

    const text = editor.getEditorState().read(() => $getRoot().getTextContent());
    expect(text).toContain('![image](assets/unused.png)');
  });
});

describe('Toolbar Insert table', () => {
  async function renderToolbarWithCaretAfterText(compact: boolean): Promise<LexicalEditor> {
    render(
      <LexicalComposer initialConfig={{ namespace: 'toolbar-table-test', nodes: [PipeTableNode], onError: (error: Error) => { throw error; } }}>
        <Toolbar compact={compact} />
        <EditorHandleCapture />
      </LexicalComposer>,
    );
    const editor = editorHolder.editor!;
    await act(async () => {
      editor.update(() => {
        const paragraph = $createParagraphNode().append($createTextNode('before'));
        $getRoot().clear().append(paragraph);
        paragraph.selectEnd();
      });
    });
    return editor;
  }

  function topLevelBlocks(editor: LexicalEditor): string[] {
    return editor.getEditorState().read(() => $getRoot().getChildren().map((child) => (
      $isPipeTableNode(child) ? 'table' : child.getTextContent()
    )));
  }

  it('adds an empty pipe table from the compact Insert menu', async () => {
    const editor = await renderToolbarWithCaretAfterText(true);
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Insert' })); });
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Insert table' })); });
    expect(topLevelBlocks(editor)).toEqual(['before', 'table', '']);
  });

  it('adds an empty pipe table from the desktop toolbar button', async () => {
    const editor = await renderToolbarWithCaretAfterText(false);
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Insert table' })); });
    expect(topLevelBlocks(editor)).toEqual(['before', 'table', '']);
  });
});

describe('Toolbar compact formatting', () => {
  it('applies Format to the browser selection after keyboard focus leaves the body', async () => {
    render(
      <LexicalComposer initialConfig={{ namespace: 'toolbar-format-range-test', onError: (error: Error) => { throw error; } }}>
        <Toolbar compact />
        <RichTextPlugin contentEditable={<ContentEditable aria-label="Note body" />} ErrorBoundary={LexicalErrorBoundary} />
        <EditorHandleCapture />
      </LexicalComposer>,
    );
    const editor = editorHolder.editor!;
    await act(async () => {
      editor.update(() => {
        const paragraph = $createParagraphNode();
        const text = $createTextNode('selected text');
        $getRoot().clear().append(paragraph.append(text));
        text.selectEnd();
      });
    });
    const root = editor.getRootElement()!;
    const domText = root.querySelector('[data-lexical-text]')!.firstChild!;
    const selection = root.ownerDocument.getSelection()!;
    root.focus();
    // The browser can already have the range while Lexical still sees the previous caret.
    selection.setBaseAndExtent(domText, 0, domText, 'selected'.length);
    const formatTrigger = screen.getByRole('button', { name: 'Format' });
    await act(async () => {
      expect(selection.toString()).toBe('selected');
      formatTrigger.focus();
      expect(selection.toString()).toBe('');
      fireEvent.click(formatTrigger);
      await new Promise((resolve) => requestAnimationFrame(resolve));
    });
    const underline = screen.getByRole('button', { name: 'Underline' });
    expect(document.activeElement).toBe(underline);
    await act(async () => { fireEvent.click(underline); });
    expect(editor.getEditorState().read(() => $getRoot().getAllTextNodes().map((node) => [
      node.getTextContent(), node.hasFormat('underline'),
    ]))).toEqual([['selected', true], [' text', false]]);
    expect(formatTrigger.getAttribute('aria-expanded')).toBe('false');
  });

  it('preserves the selected Lexical range while opening Insert overflow', async () => {
    render(
      <LexicalComposer initialConfig={{ namespace: 'toolbar-compact-test', onError: (error: Error) => { throw error; } }}>
        <Toolbar compact />
        <EditorHandleCapture />
      </LexicalComposer>,
    );
    const editor = editorHolder.editor!;
    await act(async () => {
      editor.update(() => {
        const paragraph = $createParagraphNode();
        const text = $createTextNode('selected text');
        paragraph.append(text);
        $getRoot().clear().append(paragraph);
        text.select(0, 8);
      });
    });
    await act(async () => {
      const insertTrigger = screen.getByTitle('Insert');
      insertTrigger.focus();
      fireEvent.keyDown(insertTrigger, { key: 'Enter' });
      fireEvent.click(insertTrigger); // jsdom does not synthesize the native button click from Enter
    });
    await act(async () => { await new Promise((resolve) => requestAnimationFrame(resolve)); });
    const imageItem = screen.getByTitle('Insert image');
    expect(document.activeElement).toBe(imageItem);
    const clozeItem = screen.getByTitle('Cloze deletion for flashcards');
    await act(async () => {
      fireEvent.keyDown(imageItem, { key: 'Tab' });
      clozeItem.focus(); // jsdom does not move focus for the native Tab default action
      fireEvent.keyDown(clozeItem, { key: 'Enter' });
      fireEvent.click(clozeItem);
    });
    const insertedText = editor.getEditorState().read(() => $getRoot().getTextContent());
    expect(insertedText).toBe('||text|| text');
  });

  it('restores the selected range after the asynchronous image picker returns', async () => {
    dialogMocks.open.mockResolvedValueOnce('content://media/picker/0/1');
    render(
      <LexicalComposer initialConfig={{ namespace: 'toolbar-image-range-test', onError: (error: Error) => { throw error; } }}>
        <Toolbar compact />
        <EditorHandleCapture />
      </LexicalComposer>,
    );
    const editor = editorHolder.editor!;
    await act(async () => {
      editor.update(() => {
        const paragraph = $createParagraphNode();
        const text = $createTextNode('selected text');
        paragraph.append(text);
        $getRoot().clear().append(paragraph);
        text.select(0, 8);
      });
    });
    await act(async () => {
      const insertTrigger = screen.getByTitle('Insert');
      insertTrigger.focus();
      fireEvent.click(insertTrigger);
    });
    await act(async () => {
      const imageAction = screen.getByTitle('Insert image');
      imageAction.focus();
      fireEvent.click(imageAction);
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    const insertedText = editor.getEditorState().read(() => $getRoot().getTextContent());
    expect(insertedText).toBe('![image](assets/unused.png) text');
  });

  it('closes the Format popover on Escape and restores focus to its trigger', async () => {
    render(
      <LexicalComposer initialConfig={{ namespace: 'toolbar-escape-test', onError: (error: Error) => { throw error; } }}>
        <Toolbar compact />
        <EditorHandleCapture />
      </LexicalComposer>,
    );
    const trigger = screen.getByTitle('Format');
    await act(async () => { fireEvent.click(trigger); });
    await act(async () => { fireEvent.keyDown(document, { key: 'Escape' }); });
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    await act(async () => { await new Promise((resolve) => requestAnimationFrame(resolve)); });
    expect(document.activeElement).toBe(trigger);
  });

  it('dismisses on Tab out and continues to the next toolbar control', async () => {
    render(
      <LexicalComposer initialConfig={{ namespace: 'toolbar-tab-test', onError: (error: Error) => { throw error; } }}>
        <Toolbar compact />
        <EditorHandleCapture />
      </LexicalComposer>,
    );
    const formatTrigger = screen.getByTitle('Format');
    await act(async () => { formatTrigger.focus(); fireEvent.click(formatTrigger); });
    await act(async () => { await new Promise((resolve) => requestAnimationFrame(resolve)); });
    const lastFormatAction = screen.getByTitle('Remove list');
    await act(async () => {
      lastFormatAction.focus();
      fireEvent.keyDown(lastFormatAction, { key: 'Tab' });
    });
    expect(formatTrigger.getAttribute('aria-expanded')).toBe('false');
    expect(document.activeElement).toBe(screen.getByTitle('Insert'));
  });
});
