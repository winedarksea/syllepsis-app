import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { useEffect } from 'react';
import { afterEach, describe, expect, it } from 'vitest';
import { LexicalComposer } from '@lexical/react/LexicalComposer';
import { ContentEditable } from '@lexical/react/LexicalContentEditable';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { LexicalErrorBoundary } from '@lexical/react/LexicalErrorBoundary';
import { HistoryPlugin } from '@lexical/react/LexicalHistoryPlugin';
import { RichTextPlugin } from '@lexical/react/LexicalRichTextPlugin';
import { HeadingNode, QuoteNode } from '@lexical/rich-text';
import { ListItemNode, ListNode } from '@lexical/list';
import { CodeHighlightNode, CodeNode } from '@lexical/code-core';
import { LinkNode } from '@lexical/link';
import { UNDO_COMMAND } from 'lexical';
import type { LexicalEditor } from 'lexical';
import { PipeTableNode } from './PipeTableNode';
import { PluginBlockNode } from './PluginBlockNode';
import { useToastStore } from '../../lib/toastStore';
import { $exportNoteMarkdown, $importNoteMarkdown, noteMarkdownTransformers } from '../noteMarkdown';
import { chooseTableMenuItem } from '../tableGridMenuTestHelpers';

const transformers = noteMarkdownTransformers([]);
const editorHolder: { editor: LexicalEditor | null } = { editor: null };

function ImportBodyAndCaptureEditor({ body }: { body: string }) {
  const [editor] = useLexicalComposerContext();
  useEffect(() => {
    editorHolder.editor = editor;
    editor.update(() => $importNoteMarkdown(body, transformers), { discrete: true });
  }, [body, editor]);
  return null;
}

function renderNoteBody(body: string) {
  return render(
    <LexicalComposer
      initialConfig={{
        namespace: 'pipe-table-test',
        nodes: [HeadingNode, QuoteNode, ListNode, ListItemNode, CodeNode, CodeHighlightNode, LinkNode, PluginBlockNode, PipeTableNode],
        onError: (error: Error) => { throw error; },
      }}
    >
      <RichTextPlugin
        contentEditable={<ContentEditable className="prose" aria-label="Note body" />}
        ErrorBoundary={LexicalErrorBoundary}
      />
      <HistoryPlugin />
      <ImportBodyAndCaptureEditor body={body} />
    </LexicalComposer>,
  );
}

/** Lexical commits `editor.update` in a microtask; let grid writes land before reading. */
async function settleEditorUpdates() {
  await act(async () => {});
}

function exportedBody(): string {
  let exported = '';
  editorHolder.editor!.getEditorState().read(() => { exported = $exportNoteMarkdown(transformers); });
  return exported;
}

const FIRST_TABLE = '|Name|Qty|\n|:--|--:|\n| apples |3|';
const SECOND_TABLE = '| x | y |\n| --- | --- |\n| 1 | 2 |';
const TWO_TABLE_BODY = `Intro\n\n${FIRST_TABLE}\n\nBetween\n\n${SECOND_TABLE}`;

function gridOf(cellValue: string): HTMLElement {
  return screen.getByDisplayValue(cellValue).closest('.pipe-table-block') as HTMLElement;
}

afterEach(() => {
  cleanup();
  editorHolder.editor = null;
});

describe('pipe table block in edit mode', () => {
  it('shows an untouched table as a grid and exports it byte-identical', async () => {
    renderNoteBody(TWO_TABLE_BODY);
    expect(await screen.findByDisplayValue('apples')).toBeTruthy();
    expect(screen.getByDisplayValue('Qty')).toBeTruthy();
    await settleEditorUpdates();
    expect(exportedBody()).toBe(TWO_TABLE_BODY);
  });

  it('writes a grid edit as the serialized table and leaves the other table verbatim', async () => {
    renderNoteBody(TWO_TABLE_BODY);
    fireEvent.change(await screen.findByDisplayValue('apples'), { target: { value: 'pears' } });
    await settleEditorUpdates();
    expect(exportedBody()).toBe(
      `Intro\n\n| Name | Qty |\n| :--- | ---: |\n| pears | 3 |\n\nBetween\n\n${SECOND_TABLE}`,
    );
  });

  it('keeps two edits made before Lexical commits', async () => {
    renderNoteBody(FIRST_TABLE);
    fireEvent.change(await screen.findByDisplayValue('apples'), { target: { value: 'pears' } });
    fireEvent.change(screen.getByDisplayValue('3'), { target: { value: '4' } });
    await settleEditorUpdates();
    expect(screen.getByDisplayValue('pears')).toBeTruthy();
    expect(exportedBody()).toBe('| Name | Qty |\n| :--- | ---: |\n| pears | 4 |');
  });

  it('inserts and deletes columns together with their alignment', async () => {
    renderNoteBody(FIRST_TABLE);
    await screen.findByDisplayValue('Name');
    const block = gridOf('Name');
    fireEvent.focus(within(block).getByDisplayValue('Name'));
    chooseTableMenuItem('Column', 'Insert column right', block);
    await settleEditorUpdates();
    expect(exportedBody()).toBe('| Name |  | Qty |\n| :--- | --- | ---: |\n| apples |  | 3 |');
    fireEvent.focus(within(block).getByDisplayValue('Name'));
    chooseTableMenuItem('Column', /^Delete column/, block);
    await settleEditorUpdates();
    expect(exportedBody()).toBe('|  | Qty |\n| --- | ---: |\n|  | 3 |');
  });

  it('adds and deletes rows at the focused cell', async () => {
    renderNoteBody(FIRST_TABLE);
    await screen.findByDisplayValue('apples');
    const block = gridOf('apples');
    fireEvent.focus(within(block).getByDisplayValue('Name'));
    chooseTableMenuItem('Row', 'Insert row below', block);
    await settleEditorUpdates();
    expect(exportedBody()).toBe('| Name | Qty |\n| :--- | ---: |\n|  |  |\n| apples | 3 |');
    fireEvent.focus(within(block).getByDisplayValue('apples'));
    chooseTableMenuItem('Row', /^Delete row/, block);
    await settleEditorUpdates();
    expect(exportedBody()).toBe('| Name | Qty |\n| :--- | ---: |\n|  |  |');
  });

  it('keeps focus apart between two tables in one note', async () => {
    renderNoteBody(TWO_TABLE_BODY);
    const secondTableHeader = await screen.findByDisplayValue('x');
    secondTableHeader.focus();
    fireEvent.keyDown(secondTableHeader, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(screen.getByDisplayValue('1'));

    // The at-cell controls act on the table whose cell was focused, not on the other one.
    chooseTableMenuItem('Row', /^Delete row/, gridOf('x'));
    await settleEditorUpdates();
    expect(exportedBody()).toBe(`Intro\n\n${FIRST_TABLE}\n\nBetween\n\n| x | y |\n| --- | --- |`);
    // The other table has no chosen cell, so it offers no Row menu to act with.
    expect(within(gridOf('apples')).queryByRole('button', { name: 'Row' })).toBeNull();
  });

  it('keeps arrow keys in the grid from reaching the note editor', async () => {
    renderNoteBody(FIRST_TABLE);
    const cell = await screen.findByDisplayValue('Name');
    const noteBody = screen.getByRole('textbox', { name: 'Note body' });
    let editorSawKey = false;
    noteBody.addEventListener('keydown', () => { editorSawKey = true; });
    fireEvent.keyDown(cell, { key: 'ArrowDown' });
    expect(editorSawKey).toBe(false);
  });

  it('lets Tab leave the table from its last cell without the note editor seeing the key', async () => {
    renderNoteBody(FIRST_TABLE);
    const lastCell = await screen.findByDisplayValue('3');
    const noteBody = screen.getByRole('textbox', { name: 'Note body' });
    let editorSawKey = false;
    noteBody.addEventListener('keydown', () => { editorSawKey = true; });
    lastCell.focus();
    expect(fireEvent.keyDown(lastCell, { key: 'Tab' })).toBe(true);
    expect(editorSawKey).toBe(false);
  });

  it('restores a deleted row from the undo toast', async () => {
    renderNoteBody(FIRST_TABLE);
    await screen.findByDisplayValue('apples');
    const block = gridOf('apples');
    chooseTableMenuItem('Table', /^Delete last row/, block);
    await settleEditorUpdates();
    expect(exportedBody()).toBe('| Name | Qty |\n| :--- | ---: |');
    const undoToast = useToastStore.getState().queuedToasts.at(-1)!;
    act(() => undoToast.action!.onAction());
    await settleEditorUpdates();
    expect(exportedBody()).toBe('| Name | Qty |\n| :--- | ---: |\n| apples | 3 |');
    useToastStore.getState().dismissAllToasts();
  });

  it('restores a deleted column together with its alignment from the undo toast', async () => {
    renderNoteBody(FIRST_TABLE);
    await screen.findByDisplayValue('Qty');
    const block = gridOf('Qty');
    chooseTableMenuItem('Table', /^Delete last column/, block);
    await settleEditorUpdates();
    expect(exportedBody()).toBe('| Name |\n| :--- |\n| apples |');
    const undoToast = useToastStore.getState().queuedToasts.at(-1)!;
    act(() => undoToast.action!.onAction());
    await settleEditorUpdates();
    expect(exportedBody()).toBe('| Name | Qty |\n| :--- | ---: |\n| apples | 3 |');
    useToastStore.getState().dismissAllToasts();
  });

  it('re-parses the grid when undo changes the table', async () => {
    renderNoteBody(FIRST_TABLE);
    fireEvent.change(await screen.findByDisplayValue('apples'), { target: { value: 'pears' } });
    // Shown straight away, not only once Lexical commits: a revert would move the caret.
    expect(screen.getByDisplayValue('pears')).toBeTruthy();
    await settleEditorUpdates();
    expect(screen.getByDisplayValue('pears')).toBeTruthy();
    act(() => { editorHolder.editor!.dispatchCommand(UNDO_COMMAND, undefined); });
    await settleEditorUpdates();
    expect(screen.getByDisplayValue('apples')).toBeTruthy();
    await settleEditorUpdates();
    expect(exportedBody()).toBe(FIRST_TABLE);
  });

  it('shows the source on request, and opens a table it cannot round-trip as source only', async () => {
    renderNoteBody(`${FIRST_TABLE}\n\nText\n\n| a | b |\n| --- |`);
    expect(await screen.findByText('This table can only be edited as Markdown.')).toBeTruthy();
    expect(screen.getAllByRole('textbox', { name: 'Markdown table' })).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Show as grid' })).toBeNull();

    chooseTableMenuItem('Table', 'Edit as Markdown');
    const sources = screen.getAllByRole('textbox', { name: 'Markdown table' }) as HTMLTextAreaElement[];
    expect(sources.map((source) => source.value)).toEqual([FIRST_TABLE, '| a | b |\n| --- |']);
    fireEvent.click(screen.getByRole('button', { name: 'Show as grid' }));
    expect(screen.getByDisplayValue('apples')).toBeTruthy();
  });
});
