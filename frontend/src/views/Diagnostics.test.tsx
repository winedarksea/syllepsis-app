import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Diagnostics } from './Diagnostics';
import { useStore } from '../lib/store';
import type { EmbeddingDiagnostics } from '../types';

const mocks = vi.hoisted(() => ({
  embeddingDiagnostics: vi.fn<() => Promise<EmbeddingDiagnostics>>(),
}));

vi.mock('../lib/api', () => ({ api: { embeddingDiagnostics: mocks.embeddingDiagnostics } }));

describe('Diagnostics', () => {
  afterEach(() => {
    cleanup();
    useStore.setState({ diagnosticsIssueCount: 0 });
  });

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
  it('shows the awaiting count as a status, not an issue, when that is all there is', async () => {
    mocks.embeddingDiagnostics.mockResolvedValue({
      duplicates: [],
      blind_spots: [],
      empty_notes: [],
      awaiting_embedding: [{ note_id: 'n1', title: 'Fresh capture', reason: 'missing' }],
    });
    render(<Diagnostics />);
    expect(await screen.findByText('1 awaiting embedding')).toBeTruthy();
    expect(screen.queryByText(/Healthy book/)).toBeNull();
    expect(useStore.getState().diagnosticsIssueCount).toBe(0);
  });

  it('calls the book healthy only when nothing is awaiting either', async () => {
    mocks.embeddingDiagnostics.mockResolvedValue({
      duplicates: [],
      blind_spots: [],
      empty_notes: [],
      awaiting_embedding: [],
    });
    render(<Diagnostics />);
    expect(await screen.findByText(/Healthy book/)).toBeTruthy();
    expect(screen.queryByText(/awaiting embedding/)).toBeNull();
  });
});
