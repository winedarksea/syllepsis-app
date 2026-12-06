import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Diagnostics } from './Diagnostics';
import type { EmbeddingDiagnostics } from '../types';

const mocks = vi.hoisted(() => ({
  embeddingDiagnostics: vi.fn<() => Promise<EmbeddingDiagnostics>>(),
}));

vi.mock('../lib/api', () => ({ api: { embeddingDiagnostics: mocks.embeddingDiagnostics } }));

describe('Diagnostics', () => {
  afterEach(cleanup);

  it('lists notes awaiting embedding apart from empty notes and does not call the book healthy', async () => {
    mocks.embeddingDiagnostics.mockResolvedValue({
      duplicates: [],
      blind_spots: [],
      empty_notes: [],
      awaiting_embedding: [
        { note_id: 'n1', title: 'Fresh capture', reason: 'missing' },
        { note_id: 'n2', title: 'Edited note', reason: 'stale' },
      ],
    });
    render(<Diagnostics />);
    expect(await screen.findByText('Awaiting embedding (2)')).toBeTruthy();
    expect(screen.getByText('Fresh capture')).toBeTruthy();
    expect(screen.getByText('edited since embedding')).toBeTruthy();
    expect(screen.queryByText(/Empty notes/)).toBeNull();
    expect(screen.queryByText(/Healthy book/)).toBeNull();
  });
});
