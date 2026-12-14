import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { searchHit } from '../test/searchHitFixture';
import type { SearchHit, SearchHitPassage } from '../types';
import { SearchHitRow } from './SearchHitRow';

afterEach(() => {
  cleanup();
});

function renderHitRow(hit: SearchHit = searchHit('n1', 'Gravity notes'), tabbable = true, passageCap: number | null = null) {
  const onOpen = vi.fn();
  const onOpenPassage = vi.fn();
  const onKeyDown = vi.fn();
  const onFocus = vi.fn();
  render(
    <ul>
      <SearchHitRow
        hit={hit} index={3} highlighted={false} tabbable={tabbable} query="mounting angle" passageCap={passageCap}
        onOpen={onOpen} onOpenPassage={onOpenPassage} onKeyDown={onKeyDown} onFocus={onFocus}
      />
    </ul>,
  );
  return { onOpen, onOpenPassage, onKeyDown, onFocus };
}

function literalPassage(heading: string | null, excerpt: string, quote = excerpt): SearchHitPassage {
  return { heading, heading_slug: null, excerpt, quote, match_kind: 'literal' };
}

const JOURNAL_PASSAGES = [
  literalPassage('Trial 14', 'Its mounting angle was about 4° below horizontal.'),
  literalPassage('Trial 17', 'Checked the mounting angle again after Trial 14.'),
];

describe('SearchHitRow', () => {
  it('labels the classification in sentence case', () => {
    renderHitRow(searchHit('n1', 'Gravity notes', { classification: 'factual_claim' }));
    expect(screen.getByText('Factual claim')).toBeTruthy();
    expect(screen.queryByText(/Factual Claim/)).toBeNull();
  });

  it('opens on a single click, reporting its index', () => {
    const { onOpen } = renderHitRow();
    fireEvent.click(screen.getByRole('button', { name: 'Gravity notes' }));
    expect(onOpen).toHaveBeenCalledWith(3);
  });

  it('titles an untitled hit by its first line instead of "(untitled)"', () => {
    renderHitRow(searchHit('n1', '', { first_line: 'Insulation for the north wall', summary: 'A summary' }));
    expect(screen.getByRole('button', { name: 'Insulation for the north wall' })).toBeTruthy();
    expect(screen.queryByText('(untitled)')).toBeNull();
  });

  it('uses the shared row anatomy with no empty meta-line children', () => {
    renderHitRow(searchHit('n1', 'Gravity notes', { archived: true, categories: ['physics'] }));
    const row = screen.getByRole('button', { name: 'Gravity notes' });
    expect(row.querySelector('.list-row__heading .list-row__title')?.textContent).toBe('Gravity notes');
    expect(row.querySelector('.list-row__meta')).toBeNull();
    const metaLine = row.querySelector('.list-row__meta-line')!;
    expect(metaLine.lastElementChild?.matches('time.list-row__date')).toBe(true);
    row.querySelectorAll('.list-row__meta-line > *').forEach((child) => {
      expect(child.textContent?.trim()).not.toBe('');
    });
    expect(screen.getByText('Archived')).toBeTruthy();
    expect(screen.getByText('#physics')).toBeTruthy();
  });

  it('carries its result index for the roving focus', () => {
    renderHitRow();
    expect(screen.getByRole('button', { name: 'Gravity notes' }).getAttribute('data-search-result-index')).toBe('3');
  });

  it('shows the match percentage in monospace, with the ranking breakdown on hover', () => {
    renderHitRow(searchHit('n1', 'Gravity notes', {
      relevance: 0.744,
      ranking_signals: { exact: 0.016, bm25: 0.015, vector: 0.014, total: 0.045, vector_similarity: 0.61 },
    }));
    const score = screen.getByText('74%');
    expect(score.className).toBe('sv-hit-score');
    expect(score.getAttribute('title')).toBe(
      'Relevance 74% | RRF total 0.045 = exact 0.016 + bm25 0.015 + vector 0.014 | cos 0.610',
    );
  });

  it('lists each passage as its own "Open here" button, and the title still opens the note', () => {
    const { onOpen, onOpenPassage } = renderHitRow(searchHit('n1', 'Journal', { passages: JOURNAL_PASSAGES }));
    expect(screen.getByText('2 passages')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Open here: Trial 17' }));
    expect(onOpenPassage).toHaveBeenCalledWith(3, 1);
    fireEvent.click(screen.getByRole('button', { name: 'Journal' }));
    expect(onOpen).toHaveBeenCalledWith(3);
  });

  it('says "Showing" when the row is at the passage cap, since more matches may be trimmed', () => {
    renderHitRow(searchHit('n1', 'Journal', { passages: JOURNAL_PASSAGES }), true, JOURNAL_PASSAGES.length);
    expect(screen.getByText(`Showing ${JOURNAL_PASSAGES.length} passages`)).toBeTruthy();
  });

  it('gives the plain count below the passage cap', () => {
    renderHitRow(searchHit('n1', 'Journal', { passages: JOURNAL_PASSAGES }), true, JOURNAL_PASSAGES.length + 1);
    expect(screen.getByText(`${JOURNAL_PASSAGES.length} passages`)).toBeTruthy();
  });

  it('marks only the query words in a passage excerpt and drops the snippet preview', () => {
    renderHitRow(searchHit('n1', 'Journal', { snippet: 'Snippet text', passages: JOURNAL_PASSAGES }));
    const marks = [...document.querySelectorAll('.sv-passage__match')].map((mark) => mark.textContent);
    expect(marks).toEqual(['mounting', 'angle', 'mounting', 'angle']);
    expect(screen.queryByText('Snippet text')).toBeNull();
  });

  it('opens a passage on Enter and passes the arrow keys to the row', () => {
    const { onOpenPassage, onKeyDown } = renderHitRow(searchHit('n1', 'Journal', { passages: JOURNAL_PASSAGES }));
    const passage = screen.getByRole('button', { name: 'Open here: Trial 14' });
    fireEvent.keyDown(passage, { key: 'Enter' });
    expect(onOpenPassage).toHaveBeenCalledWith(3, 0);
    fireEvent.keyDown(passage, { key: 'ArrowDown' });
    expect(onKeyDown).toHaveBeenCalledWith(expect.objectContaining({ key: 'ArrowDown' }), 3);
  });

  it('keeps passages out of the Tab order unless the row is the roving tab stop', () => {
    renderHitRow(searchHit('n1', 'Journal', { passages: JOURNAL_PASSAGES }), false);
    expect(screen.getByRole('button', { name: 'Open here: Trial 14' }).tabIndex).toBe(-1);
  });

  it('says "Related by meaning" for a meaning-only hit, without marking words', () => {
    const meaning: SearchHitPassage = {
      heading: null, heading_slug: null, excerpt: 'The bracket tilt explains the mounting bias.', quote: 'The bracket tilt', match_kind: 'meaning',
    };
    renderHitRow(searchHit('n1', 'Bracket notes', { passages: [meaning] }));
    expect(screen.getByText('Related by meaning')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Open here: passage' })).toBeTruthy();
    expect(document.querySelector('.sv-passage__match')).toBeNull();
  });

  it('says "Related by meaning" for a hit with no passage that matched only by vector', () => {
    renderHitRow(searchHit('n1', 'Bracket notes', {
      ranking_signals: { exact: 0, bm25: 0, vector: 0.02, total: 0.02, vector_similarity: 0.6 },
    }));
    expect(screen.getByText('Related by meaning')).toBeTruthy();
  });
});
