import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { draftChangePreview } from './draftChangePreview';
import { asOwnBlocks, captureTextareaDraftPassageTarget } from './draftPassageTarget';
import { markdownSectionAround } from './draftSection';

const DRAFT = '# Pump\n\nIntro.\n\n## Seals\n\nThe seal held at 10 bar.\nIt was checked.\n\nNext para.\n\n```\n# not a heading\n```\n\n## Valves\n\nNew valve.';

function textareaWith(value: string, start: number, end = start): HTMLTextAreaElement {
  const textarea = document.createElement('textarea');
  textarea.value = value;
  document.body.append(textarea);
  textarea.setSelectionRange(start, end);
  return textarea;
}

// jsdom has no editing commands: type the way the browser's insertText would.
function fakeInsertText(this: unknown, command: string, _showUi?: boolean, text = ''): boolean {
  const textarea = document.activeElement as HTMLTextAreaElement;
  if (command !== 'insertText') return false;
  const { selectionStart, selectionEnd, value } = textarea;
  textarea.value = value.slice(0, selectionStart) + text + value.slice(selectionEnd);
  return true;
}

beforeEach(() => {
  document.execCommand = vi.fn(fakeInsertText) as unknown as typeof document.execCommand;
});
afterEach(() => { document.body.innerHTML = ''; });

describe('markdownSectionAround', () => {
  it('runs from the heading above to the next heading of its level, ignoring fenced code', () => {
    const { start, end } = markdownSectionAround(DRAFT, DRAFT.indexOf('10 bar'));
    expect(DRAFT.slice(start, end)).toBe('## Seals\n\nThe seal held at 10 bar.\nIt was checked.\n\nNext para.\n\n```\n# not a heading\n```');
  });

  it('takes the top of the note above the first heading', () => {
    const body = 'Loose words.\n\n# First';
    const { start, end } = markdownSectionAround(body, 2);
    expect(body.slice(start, end)).toBe('Loose words.');
  });
});

describe('asOwnBlocks', () => {
  it('adds only the blank lines the text needs to stand alone', () => {
    expect(asOwnBlocks('a', 'X', 'b')).toBe('\n\nX\n\n');
    expect(asOwnBlocks('a\n', 'X', '\nb')).toBe('\nX\n');
    expect(asOwnBlocks('', 'X', '')).toBe('X');
  });
});

describe('Source mode draft target', () => {
  it('captures the selection inside its section, and the end of its paragraph for an insert', () => {
    const target = captureTextareaDraftPassageTarget(textareaWith(DRAFT, DRAFT.indexOf('10 bar'), DRAFT.indexOf('10 bar') + 6));
    const { selectedText, sectionText, spanInSection, insertionPoint } = target.snapshot;
    expect(selectedText).toBe('10 bar');
    expect(sectionText.slice(spanInSection!.start, spanInSection!.end)).toBe('10 bar');
    expect(sectionText.slice(0, insertionPoint!)).toBe('## Seals\n\nThe seal held at 10 bar.\nIt was checked.');
  });

  it('inserts after the caret paragraph as its own block, and Undo takes it out again', () => {
    const textarea = textareaWith(DRAFT, DRAFT.indexOf('held'));
    const outcome = captureTextareaDraftPassageTarget(textarea).insertMarkdown('Found **text**.');
    expect(outcome.applied).toBe(true);
    expect(textarea.value).toContain('It was checked.\n\nFound **text**.\n\nNext para.');
    expect(outcome.applied && outcome.undo()).toBe(true);
    expect(textarea.value).toBe(DRAFT);
  });

  it('replaces the selection, and Undo brings the selected text back', () => {
    const textarea = textareaWith(DRAFT, DRAFT.indexOf('10 bar'), DRAFT.indexOf('10 bar') + 6);
    const outcome = captureTextareaDraftPassageTarget(textarea).replaceSelection('12 bar');
    expect(textarea.value).toContain('The seal held at 12 bar.');
    expect(outcome.applied && outcome.undo()).toBe(true);
    expect(textarea.value).toBe(DRAFT);
  });

  it('refuses once the draft changed, and will not undo over a later edit', () => {
    const textarea = textareaWith(DRAFT, DRAFT.indexOf('10 bar'), DRAFT.indexOf('10 bar') + 6);
    const target = captureTextareaDraftPassageTarget(textarea);
    textarea.value = `${DRAFT} more`;
    expect(target.replaceSelection('12 bar')).toEqual({ applied: false });
    expect(target.insertMarkdown('x')).toEqual({ applied: false });
    expect(textarea.value).toBe(`${DRAFT} more`);

    const fresh = textareaWith(DRAFT, DRAFT.indexOf('10 bar'), DRAFT.indexOf('10 bar') + 6);
    const outcome = captureTextareaDraftPassageTarget(fresh).replaceSelection('12 bar');
    fresh.value += ' typed after';
    expect(outcome.applied && outcome.undo()).toBe(false);
    expect(fresh.value).toContain('12 bar');
  });

  it('refuses a replace with only a caret', () => {
    expect(captureTextareaDraftPassageTarget(textareaWith(DRAFT, 3)).replaceSelection('x')).toEqual({ applied: false });
  });
});

describe('draftChangePreview', () => {
  const snapshot = { selectedText: '10 bar', sectionText: 'Seals\n\nHeld at 10 bar.\n\nNext.', spanInSection: { start: 15, end: 21 }, insertionPoint: 22 };

  it('shows a replace in its place, with what goes out and comes in', () => {
    expect(draftChangePreview(snapshot, { kind: 'replace', markdown: '12 bar' })).toEqual({
      before: 'Seals\n\nHeld at ', removed: '10 bar', added: '12 bar', after: '.\n\nNext.', hasContext: true,
    });
  });

  it('shows an insert after the paragraph, as its own block', () => {
    const preview = draftChangePreview(snapshot, { kind: 'insert', markdown: 'Found.' });
    expect(preview.before).toBe('Seals\n\nHeld at 10 bar.');
    expect(preview.added).toBe('\n\nFound.');
    expect(preview.after).toBe('\n\nNext.');
  });

  it('shows only the change when its place in the section is unknown', () => {
    const preview = draftChangePreview({ ...snapshot, spanInSection: null }, { kind: 'replace', markdown: '12 bar' });
    expect(preview).toEqual({ before: '', removed: '10 bar', added: '12 bar', after: '', hasContext: false });
  });
});
