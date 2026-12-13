// Parity with the core: the first four cases are the bodies and expectations of the tests in
// crates/syllepsis-core/src/markdown/checklist.rs. Change both together.
import { describe, expect, it } from 'vitest';
import { checklistProgress } from './checklistProgress';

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
});
