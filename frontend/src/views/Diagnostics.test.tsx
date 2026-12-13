import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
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
    mocks.embeddingDiagnostics.mockReset();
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

  it('lists containment pairs apart from near-duplicates, contained note first, with % contained', async () => {
    mocks.embeddingDiagnostics.mockResolvedValue({
      duplicates: [
        {
          a_id: 'a', a_title: 'Long chapter', b_id: 'b', b_title: 'Pasted paragraph',
          similarity: 0.41, kind: 'containment', score: 0.93, direction: 'b_in_a',
        },
        {
          a_id: 'c', a_title: 'Twin one', b_id: 'd', b_title: 'Twin two',
          similarity: 0.97, kind: 'near_duplicate', score: 0.97, direction: 'mutual',
        },
      ],
      blind_spots: [],
      empty_notes: [],
      awaiting_embedding: [],
    });
    render(<Diagnostics />);
    expect(await screen.findByText('Repeated passages (1)')).toBeTruthy();
    expect(screen.getByText('Possible duplicates (1)')).toBeTruthy();
    expect(screen.getByText('93% contained')).toBeTruthy();
    expect(screen.queryByText('41%')).toBeNull();
    expect(screen.getByText('97%')).toBeTruthy();
    const containmentRow = screen.getByText('appears in').parentElement!;
    expect(containmentRow.textContent).toBe('Pasted paragraphappears inLong chapter93% contained');
    expect(useStore.getState().diagnosticsIssueCount).toBe(2);
  });

  it('links the duplicate sections to the review queue', async () => {
    mocks.embeddingDiagnostics.mockResolvedValue({
      duplicates: [{
        a_id: 'a', a_title: 'Alpha', b_id: 'b', b_title: 'Beta', similarity: 0.97,
        kind: 'near_duplicate', score: 0.97, direction: 'mutual',
      }],
      blind_spots: [],
      empty_notes: [],
      awaiting_embedding: [],
    });
    render(<Diagnostics />);
    fireEvent.click(await screen.findByRole('button', { name: 'Open Duplicate Review' }));
    expect(useStore.getState().view).toBe('duplicate_review');
  });

  it('offers to run the checks again from the all-clear', async () => {
    mocks.embeddingDiagnostics.mockResolvedValue({ duplicates: [], blind_spots: [], empty_notes: [], awaiting_embedding: [] });
    render(<Diagnostics />);
    const runAgain = await screen.findByRole('button', { name: 'Run checks again' });
    await waitFor(() => expect((runAgain as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(runAgain);
    await waitFor(() => expect(mocks.embeddingDiagnostics).toHaveBeenCalledTimes(2));
  });
});
