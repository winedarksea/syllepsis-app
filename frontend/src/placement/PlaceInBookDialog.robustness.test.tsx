import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useToastStore } from '../lib/toastStore';
import type { PlaceNoteResult, PlacementSuggestions } from '../types/placement';
import { REMOVED_BUT_NOT_RELOADED_MESSAGE } from './commitPlacement';
import {
  PLACED_NOTE_ID, categoryFixture, deferredReplies, findLoadedDialog, installFakeBackend, invokedArgs,
  noteFixture, openPlaceInBook, placeNoteResultFixture, primaryButton, removalPreviewFixture,
  renderPlaceInBookHost, resetPlaceInBookStore, setStoreCategories,
} from './placeInBookTestHarness';
import { usePlaceInBookDialogStore } from './placeInBookDialogStore';
import type { PlacementEditorSession } from './placeInBookTypes';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: () => false }));

const IN_BOOK_NOTE = noteFixture(PLACED_NOTE_ID, 'Boiler', { prior: { target: { note: 'n-hall' }, kind: 'new_paragraph' } });

function passThroughSession(overrides: Partial<PlacementEditorSession> = {}): PlacementEditorSession {
  return {
    saveDraftFirst: vi.fn(async () => true),
    runExclusive: vi.fn(async (work) => work()) as PlacementEditorSession['runExclusive'],
    applyPlacedNote: vi.fn(),
    ...overrides,
  };
}

async function chooseKitchenAndWaitForPlace() {
  await findLoadedDialog();
  fireEvent.click(screen.getAllByRole('option', { name: /Kitchen/ })[0]);
  await waitFor(() => expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(false));
}

function lastToast() {
  return useToastStore.getState().queuedToasts.at(-1);
}

describe('PlaceInBookDialog robustness', () => {
  beforeEach(() => {
    setStoreCategories([categoryFixture('house', 'House'), categoryFixture('garden', 'Garden')]);
    renderPlaceInBookHost();
  });

  afterEach(() => {
    cleanup();
    resetPlaceInBookStore();
    useToastStore.getState().dismissAllToasts();
  });

  it('reports a done removal when the note cannot be read back, and does not offer it again', async () => {
    let noteReads = 0;
    installFakeBackend({
      get_note: () => {
        if (noteReads++ === 0) return IN_BOOK_NOTE;
        throw new Error('disk busy');
      },
      preview_note_removal: () => removalPreviewFixture({ leaving_book: [{ id: PLACED_NOTE_ID, title: 'Boiler' }] }),
    });
    const editorSession = passThroughSession();
    const outcome = openPlaceInBook({ initialMode: 'remove', editorSession });
    await waitFor(() => expect((primaryButton('Remove from book') as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(primaryButton('Remove from book'));

    expect(await outcome).toMatchObject({ kind: 'removed' });
    expect(lastToast()?.message).toBe(REMOVED_BUT_NOT_RELOADED_MESSAGE);
    expect(editorSession.applyPlacedNote).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('resolves with the real outcome when cancelled mid-write', async () => {
    const writes = deferredReplies<PlaceNoteResult>();
    installFakeBackend({ place_note: writes.handler });
    const outcome = openPlaceInBook();
    await chooseKitchenAndWaitForPlace();
    fireEvent.click(primaryButton('Place in book'));
    await waitFor(() => expect(writes.pendingCount()).toBe(1));

    act(() => usePlaceInBookDialogStore.getState().cancelAllPendingRequests());
    const placed = placeNoteResultFixture();
    act(() => writes.resolve(0, placed));
    await expect(outcome).resolves.toEqual({ kind: 'placed', result: placed, andNext: false });
  });

  it('resolves cancelled when a write fails after its dialog was torn down', async () => {
    let rejectWrite!: (error: Error) => void;
    installFakeBackend({ place_note: () => new Promise((_, reject) => { rejectWrite = reject; }) });
    const outcome = openPlaceInBook();
    await chooseKitchenAndWaitForPlace();
    fireEvent.click(primaryButton('Place in book'));
    await waitFor(() => expect(invokedArgs('place_note')).toHaveLength(1));
    act(() => usePlaceInBookDialogStore.getState().cancelAllPendingRequests());
    act(() => rejectWrite(new Error('refused')));
    await expect(outcome).resolves.toEqual({ kind: 'cancelled' });
  });

  it('places once on a double click, and a throwing onPlaced does not reopen the write', async () => {
    installFakeBackend();
    const onPlaced = vi.fn(() => { throw new Error('caller bug'); });
    const outcome = openPlaceInBook({ onPlaced });
    await chooseKitchenAndWaitForPlace();
    const button = primaryButton('Place in book');
    fireEvent.click(button);
    fireEvent.click(button);

    expect(await outcome).toMatchObject({ kind: 'placed' });
    expect(invokedArgs('place_note')).toHaveLength(1);
    expect(lastToast()?.kind).toBe('error');
    expect(lastToast()?.message).toMatch(/follow-up step failed/);
  });

  it('moves focus to the new mode when switching between move and remove', async () => {
    installFakeBackend({}, IN_BOOK_NOTE);
    openPlaceInBook();
    await findLoadedDialog('Move in book');
    fireEvent.click(screen.getByRole('button', { name: 'Remove from book…' }));
    const onlyThisNote = await screen.findByRole('radio', { name: /Only this note/ });
    await waitFor(() => expect(document.activeElement).toBe(onlyThisNote));

    // The first control, never the filter: on a phone that would raise the keyboard.
    fireEvent.click(screen.getByRole('button', { name: 'Back to Move in book' }));
    const kindSelect = await screen.findByLabelText('Place');
    await waitFor(() => expect(document.activeElement).toBe(kindSelect));
  });

  it('leaves Home and End to the filter text caret', async () => {
    installFakeBackend();
    openPlaceInBook();
    await findLoadedDialog();
    const filter = screen.getByRole('combobox', { name: 'After which note' });
    expect(fireEvent.keyDown(filter, { key: 'Home' })).toBe(true);
    expect(fireEvent.keyDown(filter, { key: 'End' })).toBe(true);
    const listbox = screen.getByRole('listbox', { name: 'Notes to place after' });
    expect(within(listbox).queryAllByRole('option', { selected: true })).toHaveLength(0);
  });

  it('shows only the error when the targets cannot load', async () => {
    installFakeBackend({ placement_targets: () => { throw new Error('book unreadable'); } });
    openPlaceInBook();
    expect((await screen.findByRole('alert')).textContent).toMatch(/book unreadable/);
    expect(screen.queryByText(/Loading the notes in the book/)).toBeNull();
    expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(true);
  });

  it('applies the suggested heading once the category list loads after the dialog', async () => {
    setStoreCategories([]);
    const suggestion: PlacementSuggestions = { note_id: PLACED_NOTE_ID, anchors: [], category: { name: 'garden', heading: 'Garden', similarity: 0.7 } };
    installFakeBackend();
    openPlaceInBook({ suggestion });
    await findLoadedDialog();
    fireEvent.change(screen.getByLabelText('Place'), { target: { value: 'under_category' } });
    expect((screen.getByLabelText('Heading') as HTMLSelectElement).value).toBe('');

    act(() => setStoreCategories([categoryFixture('garden', 'Garden')]));
    expect((screen.getByLabelText('Heading') as HTMLSelectElement).value).toBe('garden');
    expect((screen.getByRole('checkbox', { name: /Also add category Garden/ }) as HTMLInputElement).checked).toBe(true);
  });
});
