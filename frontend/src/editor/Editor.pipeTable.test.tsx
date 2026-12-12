// A pipe-table grid inside the full note editor must survive Editor re-renders. An inline
// RichTextPlugin ErrorBoundary was a new component type on every render, which remounted every
// decorator: on phones the focused cell lost focus and the keystrokes after the first.
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import type { NoteDto } from '../types';
import { installLocalStorageStub, unlockedNote } from './editorTestFixtures';

const TABLE_BODY = 'Intro line.\n\n| Fruit | Count |\n| :--- | ---: |\n| Apple | 3 |\n';
const NOTE_WITH_TABLE = unlockedNote({ id: 'pipe-table-note', title: 'Table probe', body: TABLE_BODY });

vi.mock('../lib/api', () => ({
  api: {
    getNote: vi.fn(async () => NOTE_WITH_TABLE),
    updateNote: vi.fn(async (note: NoteDto) => ({ ...note })),
    listNotes: vi.fn(async () => []),
    noteNeighbors: vi.fn(async () => ({ previous: null, next: null })),
    overlapCandidates: vi.fn(async () => []),
    relatedNotes: vi.fn(async () => []),
    noteEditingFinished: vi.fn(async () => {}),
    noteEmbeddingDetails: vi.fn(async () => null),
    listCommentary: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    allCategories: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
    assetData: vi.fn(async () => null),
  },
}));
vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));
vi.mock('./MetaPanel', () => ({ MetaPanel: () => null }));
vi.mock('./LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('./CommentaryPanel', () => ({ CommentaryPanel: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));
vi.mock('./DrawingEditor', () => ({ DrawingEditor: () => null }));
vi.mock('../components/MarkdownRenderer', () => ({
  MarkdownRenderer: ({ markdown }: { markdown: string }) => <div>{markdown}</div>,
}));

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  useStore.setState({
    editorFocusMode: false,
    desktopSidebarCollapsed: false,
    sidebarOpen: false,
    pluginsLoaded: true,
    closeEditor: vi.fn(),
    openEditor: vi.fn(),
  });
});

describe('Editor with a pipe table', () => {
  it('keeps the focused grid cell mounted and focused when the editor re-renders', async () => {
    render(<Editor noteId={NOTE_WITH_TABLE.id} initialMode="edit" />);
    const appleCell = (await screen.findByDisplayValue('Apple')) as HTMLInputElement;
    act(() => appleCell.focus());
    expect(document.activeElement).toBe(appleCell);

    // A title edit re-renders the whole Editor (dirty state, header), as typing does.
    fireEvent.change(screen.getByLabelText('Note title'), { target: { value: 'Table probe renamed' } });

    expect(appleCell.isConnected).toBe(true);
    expect(screen.getByDisplayValue('Apple')).toBe(appleCell);
    expect(document.activeElement).toBe(appleCell);
  });
});
