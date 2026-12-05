import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import type { Overlay, World } from '../types';
import { WorldView } from './WorldView';

vi.mock('../lib/api', () => ({
  api: {
    listWorlds: vi.fn(),
    worldOverlay: vi.fn(),
    worldBackdrop: vi.fn(),
  },
}));

// Stub the canvas stage: the test only needs to observe which overlay it was handed.
vi.mock('./WorldStage', async () => {
  const { createElement } = await import('react');
  return {
    WorldStage: ({ overlay }: { overlay: { world: { id: string } } }) =>
      createElement('div', { 'data-testid': 'world-stage' }, overlay.world.id),
  };
});

const earthWorld: World = { id: 'earth', display_name: 'Earth', kind: 'geo' };
const mapWorld: World = { id: 'map', display_name: 'Map', kind: 'image' };

function overlayFor(world: World): Overlay {
  return { world, pins: [], regions: [] };
}

beforeEach(() => {
  useStore.setState({ activeWorld: null });
  vi.mocked(api.listWorlds).mockReset();
  vi.mocked(api.worldOverlay).mockReset();
  vi.mocked(api.worldBackdrop).mockReset();
  vi.mocked(api.listWorlds).mockResolvedValue([earthWorld, mapWorld]);
  vi.mocked(api.worldBackdrop).mockResolvedValue(null);
});

afterEach(() => {
  cleanup();
});

describe('WorldView', () => {
  it('shows only the latest world when an earlier overlay response resolves last', async () => {
    // Each world's overlay request stays pending until the test resolves it, so the
    // order of arrival is controlled explicitly.
    const pendingOverlayResolvers = new Map<string, (overlay: Overlay) => void>();
    vi.mocked(api.worldOverlay).mockImplementation((worldId) => new Promise<Overlay>((resolve) => {
      pendingOverlayResolvers.set(worldId, resolve);
    }));
    useStore.setState({ activeWorld: 'earth' });

    render(<WorldView />);
    await waitFor(() => expect(api.worldOverlay).toHaveBeenCalledWith('earth'));

    act(() => { useStore.setState({ activeWorld: 'map' }); });
    await waitFor(() => expect(api.worldOverlay).toHaveBeenCalledWith('map'));

    await act(async () => { pendingOverlayResolvers.get('map')!(overlayFor(mapWorld)); });
    expect((await screen.findByTestId('world-stage')).textContent).toBe('map');

    await act(async () => { pendingOverlayResolvers.get('earth')!(overlayFor(earthWorld)); });
    expect(screen.getByTestId('world-stage').textContent).toBe('map');
  });
});
