// Parity with the core: the first four cases are the bodies and expectations of the tests in
// crates/syllepsis-core/src/markdown/checklist.rs. Change both together.
import { describe, expect, it } from 'vitest';
import {
  bodyWithoutChecklistItems, checklistProgress, checklistSummary, noteChecklistSummary, openChecklistItemTexts,
} from './checklistProgress';

describe('checklistProgress (core parity)', () => {
  it('counts done and open items and skips cancelled', () => {
    const body = 'Plan\n- [x] buy wood\n- [ ] cut\n* [/] sand\n1. [?] stain colour\n'
      + '- [>] varnish\n- [-] paint\n';
    expect(checklistProgress(body)).toEqual({ done: 1, total: 5 });
  });

  it('ignores fenced code and inline code', () => {
    const body = '- [x] real\n```md\n- [ ] example in a fence\n- [x] another\n```\n'
      + '`- [ ] inline example`\n~~~\n- [ ] tilde fence\n~~~\n- [ ] run `cargo test`\n';
    expect(checklistProgress(body)).toEqual({ done: 1, total: 2 });
  });

  it('reads nested, quoted and uppercase items', () => {
    expect(checklistProgress('- [ ] parent\n  - [X] child\n> - [x] quoted\n')).toEqual({ done: 2, total: 3 });
  });

  it('ignores non-items', () => {
    const body = '[x] not a list item\n- [!] unknown marker\n- [] empty\n-[x] no space\n'
      + '- [ x] wide\nplain [ ] text\n';
    expect(checklistProgress(body)).toEqual({ done: 0, total: 0 });
  });
});

describe('next open item (core parity)', () => {
  // Core's checklist_summary sends the first of these as `next_open_item`.
  it('is the first open item that has text', () => {
    const body = 'Plan\n- [x] measure\n- [-] dropped\n- [ ] \n- [/] run `sweep`\n- [ ] report\n';
    expect(checklistProgress(body)).toEqual({ done: 1, total: 4 });
    expect(openChecklistItemTexts(body)[0]).toBe('run `sweep`');
  });

  it('is absent when nothing is open', () => {
    expect(openChecklistItemTexts('- [x] all done\n')).toEqual([]);
    expect(openChecklistItemTexts('```\n- [ ] in code\n```\n')).toEqual([]);
  });
});

describe('checklistProgress (frontend edges)', () => {
  it('keeps a longer fence open past a shorter closing-like line', () => {
    const body = '````\n```\n- [ ] still code\n````\n- [x] after\n';
    expect(checklistProgress(body)).toEqual({ done: 1, total: 1 });
  });

  it('treats an unclosed backtick as literal text', () => {
    expect(checklistProgress('- [ ] a ` stray tick\n- [x] done\n')).toEqual({ done: 1, total: 2 });
  });

  it('masks an unclosed fence to the end of the note', () => {
    expect(checklistProgress('- [x] before\n```\n- [ ] in code\n')).toEqual({ done: 1, total: 1 });
  });

  it('counts an item with no text and a CRLF line ending', () => {
    expect(checklistProgress('- [x]\r\n- [ ] next\r\n')).toEqual({ done: 1, total: 2 });
  });

  it('keeps a mid-paragraph item that cannot interrupt the paragraph inside a multi-line code span', () => {
    // An ordered item not starting at 1 and an over-indented item are paragraph continuation text,
    // so the span runs across them (pulldown-cmark masks the whole span).
    const body = 'Use `foo\n2. [ ] item one\n    - [ ] indented\nbar` please\n- [x] real\n';
    expect(checklistProgress(body)).toEqual({ done: 1, total: 1 });
  });
});

describe('checklistProgress (CommonMark block rules)', () => {
  it('reads a backtick line whose info string holds a backtick as inline code, not a fence', () => {
    expect(checklistProgress('```foo``` and more\n- [ ] task\n- [x] done\n')).toEqual({ done: 1, total: 2 });
  });

  it('keeps a tilde fence whose info string holds a backtick', () => {
    expect(checklistProgress('~~~ `md`\n- [ ] in code\n~~~\n- [x] after\n')).toEqual({ done: 1, total: 1 });
  });

  it('ends a code span at a list item that interrupts the paragraph', () => {
    const body = 'Use `foo\n- [ ] item one\n- [x] item two` please\n';
    expect(checklistProgress(body)).toEqual({ done: 1, total: 2 });
  });

  it('does not run a code span past a blank line', () => {
    expect(checklistProgress('Use `foo\n\n2. [ ] item\nbar`\n')).toEqual({ done: 0, total: 1 });
  });

  it('lets a code span cross lines inside a list item paragraph', () => {
    expect(checklistProgress('- [ ] a `x\n  more` text\n- [x] b\n')).toEqual({ done: 1, total: 2 });
  });
});

describe('checklistSummary (core parity)', () => {
  it('carries the counts and the next open item, cut on a character', () => {
    const body = 'Plan\n- [x] measure\n- [-] dropped\n- [ ] \n- [/] run `sweep`\n- [ ] report\n';
    expect(checklistSummary(body)).toEqual({ done: 1, total: 4, next_open_item: 'run `sweep`' });
    expect(checklistSummary('- [x] all done\n')).toEqual({ done: 1, total: 1, next_open_item: null });
    expect(checklistSummary('- [-] only dropped work\n')).toBeNull();
    expect(checklistSummary('```\n- [ ] in code\n```\n')).toBeNull();
    expect(Array.from(checklistSummary(`- [ ] ${'é'.repeat(500)}`)!.next_open_item!)).toHaveLength(120);
  });
});

describe('noteChecklistSummary', () => {
  const body = '- [x] a\n- [ ] b\n';
  it('trusts only the sent count for a preview, and counts a whole body itself', () => {
    const sent = { done: 4, total: 9, next_open_item: 'later' };
    expect(noteChecklistSummary({ body, body_is_preview: true, checklist: sent })).toBe(sent);
    expect(noteChecklistSummary({ body, body_is_preview: true, checklist: null })).toBeNull();
    // A whole note answers `checklist: null` whatever its body holds.
    expect(noteChecklistSummary({ body, body_is_preview: false, checklist: null })).toEqual({ done: 1, total: 2, next_open_item: 'b' });
  });

  it('is null for a PIN-locked note', () => {
    expect(noteChecklistSummary({ body, pin_locked: true, checklist: { done: 1, total: 2 } })).toBeNull();
  });
});

describe('bodyWithoutChecklistItems', () => {
  it('keeps the prose and drops items, their continuation lines and a cut last item', () => {
    expect(bodyWithoutChecklistItems('Two wedges.\n- [x] one\n  more on one\n- [-] no\n\nAfter.\n- [')).toBe('Two wedges.\n\nAfter.');
    expect(bodyWithoutChecklistItems('```\n- [ ] example\n```')).toBe('```\n- [ ] example\n```');
  });
});
