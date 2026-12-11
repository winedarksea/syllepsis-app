import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { MutableRefObject } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DrawingEditor } from './DrawingEditor';
import { queryConfirmDialog, renderConfirmDialogHost } from '../components/confirmDialogTestHelpers';
import type { NoteDto } from '../types';

// Vitest runs without globals, so RTL does not auto-unmount between tests.
afterEach(() => cleanup());

const mocks = vi.hoisted(() => ({
  readDrawingSvg: vi.fn(async () => ''),
  listNotes: vi.fn(async () => [] as NoteDto[]),
  updateNote: vi.fn(async (note: NoteDto) => note),
  exportToSvg: vi.fn(async () => document.createElementNS('http://www.w3.org/2000/svg', 'svg')),
}));

vi.mock('@excalidraw/excalidraw', () => ({
  // Hands over a stub API so getSvg treats the canvas as ready.
  Excalidraw: ({ excalidrawAPI }: { excalidrawAPI?: (api: object) => void }) => {
    excalidrawAPI?.({});
    return <div data-testid="excalidraw" />;
  },
  exportToSvg: mocks.exportToSvg,
  serializeAsJSON: vi.fn(() => '{}'),
  hashElementsVersion: vi.fn(() => 1),
  convertToExcalidrawElements: vi.fn(() => []),
}));

vi.mock('../lib/api', () => ({
  api: {
    readDrawingSvg: mocks.readDrawingSvg,
    listNotes: mocks.listNotes,
    updateNote: mocks.updateNote,
    assetData: vi.fn(async () => null),
  },
}));

function drawingNote(overrides: Partial<NoteDto> = {}): NoteDto {
  return {
    id: 'drawing-01j00000000000000000000000',
    type: 'drawing',
    title: 'Drawing',
    summary: '',
    body: '',
    categories: [],
    sorted: false,
    asset: {
      uuid: 'asset-1',
      media_type: 'image/svg+xml',
      intrinsic_dimensions: [100, 100],
      original_filename: 'drawing.svg',
    },
    metadata: {
      classification: {
        kind: 'note',
        basis: 'none',
        checkability: 'none',
        stability: 'settled',
        priority: 'standard',
        starred: false,
        stylistic_elements: [],
      },
      dates: {
        created: '2026-07-07T00:00:00Z',
        updated: '2026-07-07T00:00:00Z',
      },
      authorship: {},
      packs: {},
      kanban: {},
    },
    ...overrides,
  };
}

describe('DrawingEditor save link sync', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    const scene = {
      type: 'excalidraw',
      elements: [{ id: 'el-1', link: 'syllepsis://note/note-2' }],
      appState: {},
      files: {},
    };
    mocks.readDrawingSvg.mockResolvedValue(
      `<svg xmlns="http://www.w3.org/2000/svg"><metadata>${JSON.stringify(scene)}</metadata></svg>`,
    );
    mocks.listNotes.mockResolvedValue([
      drawingNote({ id: 'note-2', type: 'note', title: 'Linked target', asset: undefined }),
    ]);
    mocks.updateNote.mockImplementation(async (note: NoteDto) => note);
  });

  it('syncs linked-note body from the latest note and sends a baseline body', async () => {
    const getSvgRef = { current: null } as MutableRefObject<(() => Promise<string | null>) | null>;
    render(
      <DrawingEditor
        note={drawingNote({ body: 'stale body' })}
        markDirty={() => {}}
        getSvgRef={getSvgRef}
      />,
    );
    await waitFor(() => expect(mocks.readDrawingSvg).toHaveBeenCalled());
    await waitFor(() => expect(mocks.listNotes).toHaveBeenCalled());

    const latest = drawingNote({
      body: 'fresh body',
      asset: {
        uuid: 'asset-1',
        media_type: 'image/svg+xml',
        intrinsic_dimensions: [300, 200],
        original_filename: 'drawing.svg',
      },
    });
    const updated = await (getSvgRef as unknown as {
      _syncLinks: (noteForSync: NoteDto) => Promise<NoteDto>;
    })._syncLinks(latest);

    expect(updated.body).toContain('fresh body');
    expect(updated.body).toContain('[Linked target](syllepsis://note/note-2)');
    expect(mocks.updateNote).toHaveBeenCalledWith({
      ...latest,
      body: updated.body,
      baseline_body: 'fresh body',
    });
  });
});

describe('DrawingEditor export failure', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    const emptyScene = { type: 'excalidraw', elements: [], appState: {}, files: {} };
    mocks.readDrawingSvg.mockResolvedValue(
      `<svg xmlns="http://www.w3.org/2000/svg"><metadata>${JSON.stringify(emptyScene)}</metadata></svg>`,
    );
    mocks.listNotes.mockResolvedValue([]);
  });

  it('rejects instead of returning null so the save path keeps the drawing dirty', async () => {
    const getSvgRef = { current: null } as MutableRefObject<(() => Promise<string | null>) | null>;
    render(<DrawingEditor note={drawingNote()} markDirty={() => {}} getSvgRef={getSvgRef} />);
    await screen.findByTestId('excalidraw');

    mocks.exportToSvg.mockRejectedValueOnce(new Error('canvas exploded'));
    await expect(getSvgRef.current!()).rejects.toThrow(/Drawing export failed: .*canvas exploded/);
  });
});

describe('DrawingEditor canvas lifecycle', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.readDrawingSvg.mockResolvedValue(
      '<svg xmlns="http://www.w3.org/2000/svg"><metadata>{"type":"excalidraw","elements":[]}</metadata></svg>',
    );
    mocks.listNotes.mockResolvedValue([]);
  });

  it('keeps the canvas mounted when a save replaces the note object with the same asset uuid', async () => {
    const getSvgRef = { current: null } as MutableRefObject<(() => Promise<string | null>) | null>;
    const { rerender, getByTestId, queryByText } = render(
      <DrawingEditor note={drawingNote()} markDirty={() => {}} getSvgRef={getSvgRef} />,
    );
    await waitFor(() => expect(getByTestId('excalidraw')).toBeTruthy());

    // The save response carries a new asset object, but the uuid is preserved on overwrite.
    // Reloading the scene here would unmount the canvas and drop strokes drawn during the save.
    rerender(
      <DrawingEditor
        note={drawingNote({
          asset: {
            uuid: 'asset-1',
            media_type: 'image/svg+xml',
            intrinsic_dimensions: [300, 200],
            original_filename: 'drawing.svg',
          },
        })}
        markDirty={() => {}}
        getSvgRef={getSvgRef}
      />,
    );

    expect(queryByText('Loading canvas…')).toBeNull();
    expect(getByTestId('excalidraw')).toBeTruthy();
    expect(mocks.readDrawingSvg).toHaveBeenCalledTimes(1);
  });

  // The drawing lives in the note and autosaves; the picker holds only a search, so Escape closes
  // it without a discard question and leaves the canvas (and its strokes) mounted.
  it('closes the link-to-note picker on Escape at once, keeping the canvas', async () => {
    renderConfirmDialogHost();
    const getSvgRef = { current: null } as MutableRefObject<(() => Promise<string | null>) | null>;
    render(<DrawingEditor note={drawingNote()} markDirty={() => {}} getSvgRef={getSvgRef} />);
    fireEvent.click(await screen.findByRole('button', { name: 'Add Link to Note' }));
    const picker = screen.getByRole('dialog', { name: 'Add a link to a note' });
    fireEvent.change(screen.getByLabelText('Search notes'), { target: { value: 'Linked' } });

    fireEvent.keyDown(picker, { key: 'Escape' });

    expect(screen.queryByRole('dialog')).toBeNull();
    expect(queryConfirmDialog()).toBeNull();
    expect(screen.getByTestId('excalidraw')).toBeTruthy();
  });
});
