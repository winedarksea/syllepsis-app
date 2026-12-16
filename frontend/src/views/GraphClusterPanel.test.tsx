import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GraphClusterPanel } from './GraphClusterPanel';
import { addCollectedEntry, clearCollectedNotes } from '../collected/collectedNotesStore';
import { collectableNote } from '../collected/collectedNotesTestFixtures';
import { useStore } from '../lib/store';
import type { CategoryListing } from '../types';
import { resolveGraphSelection, selectionForCluster, selectionForNode, EMPTY_GRAPH_SELECTION } from './graph/graphSelection';
import { EveryRowOnScreenObserver, InertIntersectionObserver, twoClusterGraphResult } from './graph/graphTestFixtures';
import type { ResolvedGraphSelection } from './graph/graphSelection';

const api = vi.hoisted(() => ({ getNote: vi.fn(), resolveNoteLink: vi.fn(async (id: string) => id) }));
vi.mock('../lib/api', () => ({ api }));

beforeEach(() => {
  vi.stubGlobal('IntersectionObserver', InertIntersectionObserver);
  api.getNote.mockReturnValue(new Promise(() => {}));
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  useStore.setState({ categories: [] });
});

function renderPanel(selection: ResolvedGraphSelection, focusRestoredSelection = false, result = twoClusterGraphResult()) {
  const handlers = {
    onSelectCluster: vi.fn(),
    onSelectNode: vi.fn(),
    onClearSelection: vi.fn(),
    onOpenNote: vi.fn(),
    onNameCluster: vi.fn(),
  };
  render(
    <GraphClusterPanel
      result={result}
      selection={selection}
      focusRestoredSelection={focusRestoredSelection}
      {...handlers}
    />,
  );
  return handlers;
}

describe('GraphClusterPanel', () => {
  it('lists clusters as buttons when nothing is selected', () => {
    const handlers = renderPanel(EMPTY_GRAPH_SELECTION);
    const clusters = screen.getByRole('list', { name: 'Clusters' });
    fireEvent.click(within(clusters).getByRole('button', { name: /Trials/ }));
    expect(handlers.onSelectCluster).toHaveBeenCalledWith(expect.objectContaining({ label: 'Trials' }));
  });

  it('lists a selected cluster’s members with why each relates, and selecting does not open', () => {
    const result = twoClusterGraphResult();
    const handlers = renderPanel(resolveGraphSelection(result, selectionForCluster(result, result.clusters[0])));
    const members = screen.getByRole('list', { name: 'Notes in Trials' });
    const trialTwo = within(members).getByRole('button', { name: /^Trial 2/ });
    expect(trialTwo.textContent).toContain('Follows “Trial 1” in the book');
    expect(trialTwo.getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(trialTwo);
    expect(handlers.onSelectNode).toHaveBeenCalledWith('trial-2');
    expect(handlers.onOpenNote).not.toHaveBeenCalled();
    // Open and Peek only appear for the selected note.
    expect(screen.queryByRole('button', { name: /^Open/ })).toBeNull();
  });

  it('keeps a hidden category’s name out of the member reasons', () => {
    const hiddenTrials = { name: 'trials', long_name: 'trials', hidden_in_lists: true, heading_level: 2 } as CategoryListing;
    useStore.setState({ categories: [hiddenTrials] });
    const result = twoClusterGraphResult();
    renderPanel(resolveGraphSelection(result, selectionForCluster(result, result.clusters[0])));
    const members = screen.getByRole('list', { name: 'Notes in Trials' });
    expect(members.textContent).not.toContain('#trials');
  });

  it('opens the selected note only through its explicit Open button', () => {
    const result = twoClusterGraphResult();
    const handlers = renderPanel(resolveGraphSelection(result, selectionForNode(result, 'trial-2')));
    expect(screen.getByRole('button', { name: /^Trial 2/, pressed: true })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Open “Trial 2”' }));
    expect(handlers.onOpenNote).toHaveBeenCalledWith('trial-2');
  });

  it('leads the selected note with its excerpt, and can collect it', async () => {
    api.getNote.mockResolvedValue(collectableNote('trial-2', 'Trial 2', { body: 'The bias ||persisted|| after leveling.' }));
    const result = twoClusterGraphResult();
    renderPanel(resolveGraphSelection(result, selectionForNode(result, 'trial-2')));
    await screen.findByText('The bias … after leveling.');
    const collect = screen.getByRole('button', { name: 'Collect “Trial 2”', pressed: false });
    fireEvent.click(collect);
    expect(collect.getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('button', { name: 'Collected this session · 1' })).toBeTruthy();
    fireEvent.click(collect);
    expect(screen.queryByRole('button', { name: /^Collected this session/ })).toBeNull();
  });

  it('shows every member on screen with its excerpt and what it is, and marks the collected ones', async () => {
    vi.stubGlobal('IntersectionObserver', EveryRowOnScreenObserver);
    api.getNote.mockImplementation(async (id: string) => collectableNote(id, id, { body: `Opening words of ${id}.` }));
    addCollectedEntry({ noteId: 'method-b', origin: 'graph' });
    const result = twoClusterGraphResult();
    result.nodes.find((node) => node.id === 'method-a')!.classification = 'procedure';
    renderPanel(resolveGraphSelection(result, selectionForCluster(result, result.clusters[1])), false, result);
    expect(await screen.findByText('Opening words of method-a.')).toBeTruthy();
    expect(await screen.findByText('Opening words of method-b.')).toBeTruthy();
    const [procedure, collected] = within(screen.getByRole('list', { name: 'Notes in Methods' })).getAllByRole('listitem');
    expect(procedure.textContent).toContain('Procedure');
    expect(procedure.textContent).not.toContain('Collected');
    expect(collected.textContent).toContain('Collected');
    clearCollectedNotes();
  });

  it('shows no excerpt of a note kept out of search, and does not offer to collect it', async () => {
    api.getNote.mockResolvedValue(collectableNote('trial-2', 'Trial 2', { body: 'Private words.', categories: ['sealed'] }));
    useStore.setState({ categories: [{ name: 'sealed', exclude_from_search: true } as CategoryListing] });
    const result = twoClusterGraphResult();
    renderPanel(resolveGraphSelection(result, selectionForNode(result, 'trial-2')));
    await waitFor(() => expect(screen.queryByRole('button', { name: /^Collect/ })).toBeNull());
    expect(screen.queryByText(/Private words/)).toBeNull();
    expect(screen.getByRole('button', { name: 'Peek at “Trial 2”' })).toBeTruthy();
  });

  it('hands the cluster and its members to the host for naming', () => {
    const result = twoClusterGraphResult();
    const handlers = renderPanel(resolveGraphSelection(result, selectionForCluster(result, result.clusters[1])));
    fireEvent.click(screen.getByRole('button', { name: 'Name this cluster…' }));
    const [cluster, members] = handlers.onNameCluster.mock.calls[0];
    expect(cluster.label).toBe('Methods');
    expect(members.map((member: { id: string }) => member.id)).toEqual(['method-a', 'method-b']);
  });

  it('says why an outlier is in no cluster and still offers Open', () => {
    const result = twoClusterGraphResult();
    renderPanel(resolveGraphSelection(result, selectionForNode(result, 'stray')));
    expect(screen.getByText('An outlier: not close enough to any cluster')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Open “Stray thought”' })).toBeTruthy();
  });

  it('focuses the restored selection when coming back from the editor', () => {
    const result = twoClusterGraphResult();
    renderPanel(resolveGraphSelection(result, selectionForNode(result, 'trial-1')), true);
    expect(document.activeElement).toBe(screen.getByRole('button', { name: /^Trial 1/, pressed: true }));
  });
});
