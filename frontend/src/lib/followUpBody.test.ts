import { describe, expect, it } from 'vitest';
import { followUpBody, newWorkItems, suggestedFollowUpTitle } from './followUpBody';
import { openChecklistItemTexts } from './checklistProgress';

const ORIGINAL_ID = 'note-elevation-write-up-01jf0000000000000000000000';

describe('followUpBody (core parity: follow_up_tests.rs)', () => {
  it('lists the items as open checkboxes, then links back to the original', () => {
    expect(followUpBody(['Draft paragraph', 'Ask for review'], 'Elevation write-up', ORIGINAL_ID)).toBe(
      '- [ ] Draft paragraph\n- [ ] Ask for review\n\nFollow-up to '
      + `[Elevation write-up](syllepsis://note/${ORIGINAL_ID})\n`,
    );
  });

  it('escapes brackets in the link text', () => {
    expect(followUpBody(['x'], 'Plan [v2]', ORIGINAL_ID)).toContain('[Plan \\[v2\\]](syllepsis://note/');
  });
});

describe('follow-up inputs', () => {
  it('turns typed new work into one item per non-blank line', () => {
    expect(newWorkItems('  Ask for review \r\n\n Send draft\n')).toEqual(['Ask for review', 'Send draft']);
  });

  it('suggests a title from the original', () => {
    expect(suggestedFollowUpTitle(' Elevation write-up ')).toBe('Follow-up: Elevation write-up');
  });

  it('offers only open, non-empty, non-code checklist items, as core reads their text', () => {
    const body = '- [x] Collect trial errors\n- [ ] Plot error by elevation  \n* [/] Draft paragraph\r\n'
      + '- [-] Dropped idea\n- [ ] \n```\n- [ ] example in a fence\n```\n1. [>] Later\n';
    expect(openChecklistItemTexts(body)).toEqual(['Plot error by elevation', 'Draft paragraph', 'Later']);
  });
});
