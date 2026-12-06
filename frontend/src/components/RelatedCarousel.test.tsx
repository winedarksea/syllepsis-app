import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { RelatedCarousel } from './RelatedCarousel';
import type { RelatedNote } from '../types';

const mocks = vi.hoisted(() => ({
  relatedNotes: vi.fn<(id: string) => Promise<RelatedNote[]>>(),
}));

vi.mock('../lib/api', () => ({ api: { relatedNotes: mocks.relatedNotes } }));

describe('RelatedCarousel', () => {
  afterEach(cleanup);

  it('shows the raw cosine, not the category-boosted ranking score', async () => {
    mocks.relatedNotes.mockResolvedValue([
      {
        note_id: 'n2',
        title: 'Compost guide',
        summary: '',
        categories: ['garden'],
        similarity: 1,
        raw_similarity: 0.8,
        shares_category: true,
      },
    ]);
    render(<RelatedCarousel noteId="n1" collapsed={false} />);
    expect(await screen.findByText('80%')).toBeTruthy();
    expect(screen.queryByText('100%')).toBeNull();
    expect(screen.getByTitle('80% similar')).toBeTruthy();
  });
});
