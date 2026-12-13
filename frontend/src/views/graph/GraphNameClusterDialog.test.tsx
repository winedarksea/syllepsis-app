import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { placementApi } from '../../lib/placementApi';
import type { CategoryListing } from '../../types';
import { GraphNameClusterDialog } from './GraphNameClusterDialog';
import { groupNodesByCluster } from './graphSelection';
import { twoClusterGraphResult } from './graphTestFixtures';

vi.mock('../../lib/placementApi', () => ({ placementApi: { bulkAddNoteCategory: vi.fn() } }));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

const trials = groupNodesByCluster(twoClusterGraphResult().nodes).get(0)!;
const hiddenCategory = { name: 'secret', long_name: 'Secret', hidden_in_lists: true } as CategoryListing;

function renderDialog() {
  const onCategoryAdded = vi.fn();
  const onClose = vi.fn();
  render(
    <GraphNameClusterDialog
      clusterLabel="Trials"
      members={trials}
      categories={[hiddenCategory]}
      onClose={onClose}
      onCategoryAdded={onCategoryAdded}
    />,
  );
  return { onCategoryAdded, onClose };
}

function typeCategoryAndPreview(name: string) {
  fireEvent.change(screen.getByLabelText('Category'), { target: { value: name } });
  fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
}

describe('Name this cluster', () => {
  it('previews which notes gain the category before writing anything', () => {
    renderDialog();
    typeCategoryAndPreview('angles');
    expect(screen.getByRole('heading', { name: 'Add #angles to 2 notes?' })).toBeTruthy();
    expect(screen.getByText('Already has #angles')).toBeTruthy();
    expect(screen.getAllByText('Gains #angles')).toHaveLength(2);
    expect(screen.getByText(/Every note stays where it is in the book/)).toBeTruthy();
    expect(placementApi.bulkAddNoteCategory).not.toHaveBeenCalled();
  });

  it('adds the category to every member in one call and reports each note', async () => {
    vi.mocked(placementApi.bulkAddNoteCategory).mockResolvedValue({
      category: 'angles',
      warnings: [],
      notes: [
        { note_id: 'trial-1', outcome: { kind: 'added' } },
        { note_id: 'trial-2', outcome: { kind: 'already_tagged' } },
        { note_id: 'trial-3', outcome: { kind: 'failed', reason: 'disk full' } },
      ],
    });
    const { onCategoryAdded } = renderDialog();
    typeCategoryAndPreview('#angles');
    fireEvent.click(screen.getByRole('button', { name: 'Add #angles' }));
    expect(await screen.findByRole('heading', { name: '#angles: 2 of 3 notes tagged' })).toBeTruthy();
    expect(placementApi.bulkAddNoteCategory).toHaveBeenCalledWith(['trial-1', 'trial-2', 'trial-3'], 'angles');
    expect(screen.getByText('Not changed: disk full')).toBeTruthy();
    expect(screen.getByText('Mounting angle retest')).toBeTruthy();
    expect(onCategoryAdded).toHaveBeenCalledTimes(1);
  });

  it('keeps the preview and says nothing changed when core refuses the category', async () => {
    vi.mocked(placementApi.bulkAddNoteCategory).mockRejectedValue(new Error('category refused'));
    const { onCategoryAdded } = renderDialog();
    typeCategoryAndPreview('angles');
    fireEvent.click(screen.getByRole('button', { name: 'Add #angles' }));
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('Nothing was changed'));
    expect(onCategoryAdded).not.toHaveBeenCalled();
  });

  it('refuses names core would refuse before previewing', () => {
    renderDialog();
    typeCategoryAndPreview('two words');
    expect(screen.getByRole('alert').textContent).toBe('Category names have no spaces');
    typeCategoryAndPreview('secret');
    expect(screen.getByRole('alert').textContent).toContain('#secret is hidden');
  });
});
