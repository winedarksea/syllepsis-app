// Parity with the core: the first six cases are the bodies and expectations of the tests in
// crates/syllepsis-core/src/markdown/checklist.rs. Change both together.
import { describe, expect, it } from 'vitest';
import {
  bodyWithoutChecklistItems, checklistProgress, checklistSummary, noteChecklistSummary, openChecklistItemTexts,
} from './checklistProgress';

const nextOpenItemOf = (body: string) => checklistSummary(body)?.next_open_item;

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

  it('leaves out items inside comments (core "comments" cases)', () => {
    const multiLine = '%%\n- [ ] private\n- [x] old\n%%\n- [x] done\n- [ ] report\n';
    expect(checklistProgress(multiLine)).toEqual({ done: 1, total: 2 });
    expect(openChecklistItemTexts(multiLine)).toEqual(['report']);
    expect(checklistProgress('- [ ] %%only a comment%%\n- [ ] call %%é, about pay%% lab\n')).toEqual({ done: 0, total: 2 });
    expect(checklistProgress('- [ ] call %%ask\n- [ ] about pay%%\n- [ ] write\n')).toEqual({ done: 0, total: 2 });
    expect(checklistProgress('%%\n```\n%%\n- [ ] real\n')).toEqual({ done: 0, total: 1 });
    expect(checklistProgress('- [ ] 50%% off\n- [ ] open\n')).toEqual({ done: 0, total: 2 });
  });

  it('ignores indented code but not nested items (core "indented code" cases)', () => {
    expect(checklistProgress('Example:\n\n    - [ ] sample\n    - [x] other\n\n- [ ] real\n')).toEqual({ done: 0, total: 1 });
    expect(checklistProgress('- [ ] parent\n\n      - [ ] sample\n\n    - [x] nested\n')).toEqual({ done: 1, total: 2 });
    expect(checklistProgress('- [ ] a\n    - [ ] b\n        - [x] c\n\n        - [ ] d\n')).toEqual({ done: 1, total: 4 });
    expect(checklistProgress('1. [ ] a\n\t- [ ] b\n\n\t\t- [x] c\n')).toEqual({ done: 1, total: 3 });
    expect(checklistProgress('Text\n    - [ ] continues the paragraph\n')).toEqual({ done: 0, total: 1 });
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
  it('leaves comments out', () => {
    expect(nextOpenItemOf('- [ ] %%only a comment%%\n- [ ] call %%é, about pay%% lab\n')).toBe('call lab');
    expect(nextOpenItemOf('- [ ] call %%ask\n- [ ] about pay%%\n- [ ] write\n')).toBe('call');
  });

  it('is masked before it is cut, while carried items keep their text', () => {
    const answer = 'secret '.repeat(40);
    const body = `- [ ] Recall ||c1::${answer}|hint|| and %%${answer}%% go on\n`;
    expect(nextOpenItemOf(body)).toBe('Recall … and go on');
    expect(openChecklistItemTexts(body)[0]).toContain(answer);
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

  it('measures quoted and tab-indented items from their own margin', () => {
    expect(checklistProgress('> \t- [x] quoted item\n')).toEqual({ done: 1, total: 1 });
    expect(checklistProgress('>     - [x] quoted code\n- [ ] real\n')).toEqual({ done: 0, total: 1 });
    // A quote at the margin ends the list before it, so the last line is no longer nested.
    expect(checklistProgress('- [ ] a\n> quoted\n\n    - [x] code\n')).toEqual({ done: 0, total: 1 });
    expect(checklistProgress('-      [ ] code in an item\n- [ ] real\n')).toEqual({ done: 0, total: 1 });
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

  it.each([
    ['opens on an item line', '- [ ] a %% secret\nmore secret %%\nAfter.'],
    ['closes on an item line', '%% secret\n- [ ] secret item %%\nAfter.'],
    ['was cut by the preview', 'After.\n- [ ] a %% secret\nmore secret'],
  ])('never shows the rest of a comment that %s', (_case, body) => {
    expect(bodyWithoutChecklistItems(body).trim()).toBe('After.');
  });
});
