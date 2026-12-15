import { describe, expect, it } from 'vitest';
import type { RenderItem } from '../../types';
import { NEIGHBOUR_WITHOUT_TEXT_LABELS, neighbourProseFromBook } from './bookNeighbourProse';

function note(id: string, fields: { body?: string; summary?: string; pin_locked?: boolean }): RenderItem {
  return {
    kind: 'note', id, title: id, summary: '', body: '', join: 'new_paragraph',
    list_depth: 0, indented: false, numbered: false, pin_locked: false, ...fields,
  };
}

describe('neighbourProseFromBook', () => {
  it('quotes the sentence on the side that touches the placed note', () => {
    const lookup = neighbourProseFromBook([note('a', { body: 'First thing here. Last thing here.' })]);
    expect(lookup('a', 'last-sentence')).toEqual({ kind: 'sentence', text: 'Last thing here.' });
    expect(lookup('a', 'first-sentence')).toEqual({ kind: 'sentence', text: 'First thing here.' });
  });

  it('never quotes a locked note, even if its text were present', () => {
    const lookup = neighbourProseFromBook([note('a', { body: 'A secret sentence.', pin_locked: true })]);
    expect(lookup('a', 'last-sentence')).toEqual({ kind: 'no-text', label: NEIGHBOUR_WITHOUT_TEXT_LABELS.locked });
  });

  it('labels an empty note, falls back to the summary like Book View, and ignores unknown notes', () => {
    const lookup = neighbourProseFromBook([note('empty', {}), note('summary', { summary: 'Only a summary.' })]);
    expect(lookup('empty', 'first-sentence')).toEqual({ kind: 'no-text', label: NEIGHBOUR_WITHOUT_TEXT_LABELS.empty });
    expect(lookup('summary', 'first-sentence')).toEqual({ kind: 'sentence', text: 'Only a summary.' });
    expect(lookup('hidden-from-book-view', 'first-sentence')).toBeNull();
  });
});
