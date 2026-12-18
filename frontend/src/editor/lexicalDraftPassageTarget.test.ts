import { createEmptyHistoryState, registerHistory } from '@lexical/history';
import { $getRoot, $getSelection, $isRangeSelection, $isTextNode, type LexicalEditor } from 'lexical';
import { afterEach, describe, expect, it } from 'vitest';
import type { DraftPassageTarget } from './draftPassageTarget';
import { $captureLexicalDraftPassageTarget } from './lexicalDraftPassageTarget';
import { $importNoteMarkdown, noteMarkdownTransformers } from './noteMarkdown';
import { createNoteEditor, exportEditor } from './noteMarkdownTestHelpers';

const TRANSFORMERS = noteMarkdownTransformers([]);
const HISTORY_MERGE_DELAY_MILLISECONDS = 0;
const DRAFT = '# Pump\n\nIntro line.\n\n## Seals\n\nThe seal held at 10 bar.\n\nIt was checked twice.\n\n## Valves\n\nThe valve is new.';

let mounted: HTMLElement[] = [];
afterEach(() => {
  mounted.forEach((element) => element.remove());
  mounted = [];
});

/** A mounted editor holding `markdown`, with undo history. */
function draftEditor(markdown = DRAFT): LexicalEditor {
  const editor = createNoteEditor();
  const root = document.createElement('div');
  root.contentEditable = 'true';
  document.body.append(root);
  mounted.push(root);
  editor.setRootElement(root);
  registerHistory(editor, createEmptyHistoryState(), HISTORY_MERGE_DELAY_MILLISECONDS);
  editor.update(() => $importNoteMarkdown(markdown, TRANSFORMERS), { discrete: true });
  return editor;
}

/** Selects `text` (or puts the caret after it, `collapsed`) and captures the target there. */
function captureAt(editor: LexicalEditor, text: string, collapsed = false): DraftPassageTarget {
  let target: DraftPassageTarget | null = null;
  editor.update(() => {
    const node = $getRoot().getAllTextNodes().find((candidate) => candidate.getTextContent().includes(text));
    if (!node || !$isTextNode(node)) throw new Error(`no text node holds ${text}`);
    const start = node.getTextContent().indexOf(text);
    node.select(collapsed ? start + text.length : start, start + text.length);
    const selection = $getSelection();
    if (!$isRangeSelection(selection)) throw new Error('no range selection');
    target = $captureLexicalDraftPassageTarget(editor, selection, TRANSFORMERS);
  }, { discrete: true });
  return target!;
}

describe('Edit mode draft target', () => {
  it('reads the selection and its heading section, with the selection placed in it', () => {
    const target = captureAt(draftEditor(), '10 bar');
    expect(target.snapshot.selectedText).toBe('10 bar');
    expect(target.snapshot.sectionText).toBe('Seals\n\nThe seal held at 10 bar.\n\nIt was checked twice.');
    const span = target.snapshot.spanInSection!;
    expect(target.snapshot.sectionText.slice(span.start, span.end)).toBe('10 bar');
    expect(target.snapshot.sectionText.slice(0, target.snapshot.insertionPoint!)).toBe('Seals\n\nThe seal held at 10 bar.');
  });

  it('takes a section under a higher heading up to the next heading of its level', () => {
    const target = captureAt(draftEditor(), 'Intro', true);
    expect(target.snapshot.selectedText).toBe('');
    expect(target.snapshot.sectionText.startsWith('Pump\n\nIntro line.\n\nSeals')).toBe(true);
    expect(target.snapshot.sectionText.endsWith('The valve is new.')).toBe(true);
  });

  it('inserts the passage as blocks after the caret\'s paragraph, and one undo takes it out', async () => {
    const editor = draftEditor();
    const target = captureAt(editor, 'checked twice.', true);
    const outcome = target.insertMarkdown('The seal held at **12 bar**.\n\nFrom [Log › Seals](syllepsis://note/abc#seals)');
    expect(outcome.applied).toBe(true);
    const exported = exportEditor(editor, TRANSFORMERS);
    expect(exported).toContain('It was checked twice.\n\nThe seal held at **12 bar**.\n\nFrom [Log › Seals](syllepsis://note/abc#seals)');
    expect(exported).toContain('## Valves');
    expect(outcome.applied && outcome.undo()).toBe(true);
    await Promise.resolve();
    expect(exportEditor(editor, TRANSFORMERS)).toBe(exportEditor(draftEditor(), TRANSFORMERS));
  });

  it('replaces the selected words in place', () => {
    const editor = draftEditor();
    const outcome = captureAt(editor, '10 bar').replaceSelection('12 bar');
    expect(outcome.applied).toBe(true);
    expect(exportEditor(editor, TRANSFORMERS)).toContain('The seal held at 12 bar.');
    expect(exportEditor(editor, TRANSFORMERS)).not.toContain('10 bar');
  });

  it('refuses when the selected text changed since it was captured, leaving the draft as it is', () => {
    const editor = draftEditor();
    const target = captureAt(editor, '10 bar');
    editor.update(() => {
      const node = $getRoot().getAllTextNodes().find((candidate) => candidate.getTextContent().includes('10 bar'))!;
      node.setTextContent('The seal held at 11 bar.');
    }, { discrete: true });
    const before = exportEditor(editor, TRANSFORMERS);
    expect(target.replaceSelection('12 bar')).toEqual({ applied: false });
    expect(target.insertMarkdown('New text.')).toEqual({ applied: false });
    expect(exportEditor(editor, TRANSFORMERS)).toBe(before);
  });

  it('will not undo once the writer edited after the change', () => {
    const editor = draftEditor();
    const outcome = captureAt(editor, '10 bar').replaceSelection('12 bar');
    editor.update(() => { $getRoot().getLastChild()?.remove(); }, { discrete: true });
    expect(outcome.applied && outcome.undo()).toBe(false);
    expect(exportEditor(editor, TRANSFORMERS)).toContain('12 bar');
  });

  it('refuses a replace without a selection', () => {
    expect(captureAt(draftEditor(), 'Intro', true).replaceSelection('x')).toEqual({ applied: false });
  });
});
