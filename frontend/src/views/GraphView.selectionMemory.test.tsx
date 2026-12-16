import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useStore } from '../lib/store';
import type { BookInfo } from '../types';
import { forgetAllGraphViewMemory } from './graph/graphViewMemory';
import { InertIntersectionObserver, twoClusterGraphResult } from './graph/graphTestFixtures';
import { GraphView } from './GraphView';

const apiMocks = vi.hoisted(() => ({
  getBookConfig: vi.fn(),
  localModelAvailability: vi.fn(),
  graphAnalysis: vi.fn(),
  sidebarSummary: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));
vi.mock('./GraphControls', () => ({ GraphControls: () => null }));

function openBook(path: string) {
  act(() => useStore.getState().setBook({ name: path, path } as BookInfo));
}

async function renderGraphView() {
  const view = render(<GraphView />);
  await screen.findByRole('complementary', { name: 'Graph selection' });
  return view;
}

const svgViewBox = () => document.querySelector('svg.gv-svg')?.getAttribute('viewBox');

describe('GraphView selection and camera survive leaving for the editor', () => {
  beforeEach(() => {
    vi.stubGlobal('IntersectionObserver', InertIntersectionObserver);
    forgetAllGraphViewMemory();
    apiMocks.getBookConfig.mockResolvedValue({ embedding: { model_id: 'test-embedder' } });
    apiMocks.localModelAvailability.mockResolvedValue(null);
    apiMocks.graphAnalysis.mockResolvedValue(twoClusterGraphResult());
    openBook('/books/sound');
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('restores the selected note and the camera after Open and Back', async () => {
    act(() => useStore.getState().setView('graph'));
    const first = await renderGraphView();
    fireEvent.click(screen.getByRole('button', { name: /^Trials/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Trial 2/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Zoom in' }));
    const zoomedViewBox = svgViewBox();

    fireEvent.click(screen.getByRole('button', { name: 'Open “Trial 2”' }));
    expect(useStore.getState().editingNoteId).toBe('trial-2');
    expect(useStore.getState().view).toBe('editor');
    first.unmount();

    act(() => useStore.getState().closeEditor());
    expect(useStore.getState().view).toBe('graph');
    await renderGraphView();
    const restoredRow = await screen.findByRole('button', { name: /^Trial 2/, pressed: true });
    expect(document.activeElement).toBe(restoredRow);
    expect(svgViewBox()).toBe(zoomedViewBox);
  });

  it('keeps keyboard focus in the panel when choosing a cluster and going back to the list', async () => {
    await renderGraphView();
    fireEvent.click(screen.getByRole('button', { name: /^Trials/ }));
    expect(document.activeElement).toBe(screen.getByRole('button', { name: /^Mounting angle retest/ }));
    fireEvent.click(screen.getByRole('button', { name: '‹ All clusters' }));
    expect(document.activeElement).toBe(screen.getByRole('button', { name: /^Trials/ }));
  });

  it('keeps each book’s selection to itself', async () => {
    const first = await renderGraphView();
    fireEvent.click(screen.getByRole('button', { name: /^Methods/ }));
    first.unmount();

    openBook('/books/other');
    await renderGraphView();
    expect(screen.getByRole('list', { name: 'Clusters' })).toBeTruthy();
  });
});
