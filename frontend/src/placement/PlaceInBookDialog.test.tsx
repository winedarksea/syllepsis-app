import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { currentPossibleWriteRevision } from '../lib/ipcWriteRevision';
import { useToastStore } from '../lib/toastStore';
import type { PlacementPreview, PlacementSuggestions } from '../types/placement';
import {
  PLACED_NOTE_ID, categoryFixture, deferredReplies, findLoadedDialog, installFakeBackend, invokedArgs,
  noteFixture, openPlaceInBook, placeNoteResultFixture, placementPreviewFixture, primaryButton,
  renderPlaceInBookHost, resetPlaceInBookStore, setStoreCategories, stubPointerMediaQuery, writeCommandsInvoked,
} from './placeInBookTestHarness';
import type { PlacementEditorSession } from './placeInBookTypes';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: () => false }));

const GARDEN_SUGGESTION: PlacementSuggestions = {
  note_id: PLACED_NOTE_ID,
  anchors: [{
    note_id: 'n-beds', title: 'Raised beds', summary: '', body_first_line: '', chapter_path: ['Garden'], similarity: 0.8,
  }],
  category: { name: 'garden', heading: 'Garden', similarity: 0.7 },
};

function chooseOption(name: string | RegExp) {
  fireEvent.click(screen.getAllByRole('option', { name })[0]);
}

async function waitForPlaceEnabled(name: string | RegExp = 'Place in book') {
  await waitFor(() => expect((primaryButton(name) as HTMLButtonElement).disabled).toBe(false));
}

describe('PlaceInBookDialog', () => {
  beforeEach(() => {
    setStoreCategories([categoryFixture('house', 'House'), categoryFixture('garden', 'Garden')]);
    renderPlaceInBookHost();
  });

  afterEach(() => {
    cleanup();
    resetPlaceInBookStore();
    useToastStore.getState().dismissAllToasts();
  });

  it('places manually with zero suggestions', async () => {
    installFakeBackend();
    const outcome = openPlaceInBook();
    await findLoadedDialog('Place in book');
    expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(true);

    chooseOption(/Kitchen/);
    await screen.findByText('Pantry');
    await waitForPlaceEnabled();
    fireEvent.click(primaryButton('Place in book'));

    const settled = await outcome;
    expect(settled.kind).toBe('placed');
    expect(invokedArgs('place_note')).toEqual([{
      id: PLACED_NOTE_ID,
      target: { kind: 'after_note', after_id: 'n-kitchen', join: 'new_paragraph' },
      addCategory: null,
    }]);
  });

  it('sends no write while kinds, targets and joins change, nor on Cancel', async () => {
    installFakeBackend();
    const revisionBefore = currentPossibleWriteRevision();
    const outcome = openPlaceInBook();
    await findLoadedDialog();

    chooseOption(/Hallway/);
    fireEvent.change(screen.getByLabelText('Join'), { target: { value: 'bullet_point' } });
    fireEvent.click(screen.getByRole('button', { name: 'Change location' }));
    fireEvent.change(screen.getByLabelText('Place'), { target: { value: 'under_category' } });
    fireEvent.change(screen.getByLabelText('Heading'), { target: { value: 'garden' } });
    await waitFor(() => expect(invokedArgs('preview_note_placement').at(-1)).toEqual({
      id: PLACED_NOTE_ID, target: { kind: 'under_category', category: 'garden' }, addCategory: null,
    }));
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

    await expect(outcome).resolves.toEqual({ kind: 'cancelled' });
    expect(writeCommandsInvoked()).toEqual([]);
    expect(currentPossibleWriteRevision()).toBe(revisionBefore);
  });

  it('resolves cancelled on Escape without writing', async () => {
    installFakeBackend();
    const outcome = openPlaceInBook({ suggestion: GARDEN_SUGGESTION });
    const dialog = await findLoadedDialog();
    fireEvent.keyDown(dialog, { key: 'Escape' });
    await expect(outcome).resolves.toEqual({ kind: 'cancelled' });
    expect(writeCommandsInvoked()).toEqual([]);
  });

  it('ignores a preview reply that arrives after a newer choice', async () => {
    const previews = deferredReplies<PlacementPreview>();
    installFakeBackend({ preview_note_placement: previews.handler });
    openPlaceInBook();
    await findLoadedDialog();

    chooseOption(/Hallway/);
    await waitFor(() => expect(previews.pendingCount()).toBe(1));
    fireEvent.click(screen.getByRole('button', { name: 'Change location' }));
    chooseOption(/Kitchen/);
    await waitFor(() => expect(previews.pendingCount()).toBe(2));

    act(() => previews.resolve(1, placementPreviewFixture({ next: { id: 'n-pantry', title: 'Pantry' } })));
    await screen.findByText('Pantry');
    act(() => previews.resolve(0, placementPreviewFixture({ next: { id: 'n-stale', title: 'Stale neighbour' } })));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(screen.queryByText('Stale neighbour')).toBeNull();
    expect(screen.getByText('Pantry')).toBeTruthy();
  });

  it('shows a refusal and keeps the primary button disabled', async () => {
    installFakeBackend({ preview_note_placement: () => placementPreviewFixture({ refusal_reason: 'That note is locked.' }) });
    openPlaceInBook();
    await findLoadedDialog();
    chooseOption(/Kitchen/);
    await screen.findByText('That note is locked.');
    expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(true);
  });

  it('says who will follow and when Book View will not show the note', async () => {
    installFakeBackend({
      preview_note_placement: () => placementPreviewFixture({
        newly_following: [{ id: 'n-pantry', title: 'Pantry' }], shown_in_book_view: false,
      }),
    });
    openPlaceInBook();
    await findLoadedDialog();
    chooseOption(/Kitchen/);
    await screen.findByText('Pantry will now follow this note.');
    expect(screen.getByText(/Book View will not show this note/)).toBeTruthy();
  });

  it('pre-fills the suggested target and category, and declining the category sends none', async () => {
    installFakeBackend();
    const outcome = openPlaceInBook({ suggestion: GARDEN_SUGGESTION });
    await findLoadedDialog();
    const categoryCheckbox = () => screen.getByRole('checkbox', { name: /Also add category Garden/ }) as HTMLInputElement;
    expect(categoryCheckbox().checked).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Change location' }));
    expect(screen.getAllByRole('option', { name: /Raised beds/ })[0].getAttribute('aria-selected')).toBe('true');
    await waitFor(() => expect(invokedArgs('preview_note_placement')[0]).toEqual({
      id: PLACED_NOTE_ID, target: { kind: 'after_note', after_id: 'n-beds', join: 'new_paragraph' }, addCategory: 'garden',
    }));

    fireEvent.click(categoryCheckbox());
    await waitFor(() => expect(invokedArgs('preview_note_placement').at(-1)?.addCategory).toBeNull());
    await waitForPlaceEnabled();
    fireEvent.click(primaryButton('Place in book'));
    await outcome;
    expect(invokedArgs('place_note')[0].addCategory).toBeNull();
  });

  it('with an editor session saves first, places inside runExclusive and applies the note', async () => {
    const steps: string[] = [];
    const placed = placeNoteResultFixture();
    installFakeBackend({ place_note: () => { steps.push('place_note'); return placed; } });
    const editorSession: PlacementEditorSession = {
      saveDraftFirst: vi.fn(async () => { steps.push('saveDraftFirst'); return true; }),
      runExclusive: vi.fn(async (work) => {
        steps.push('hold');
        try { return await work(); } finally { steps.push('release'); }
      }) as PlacementEditorSession['runExclusive'],
      applyPlacedNote: vi.fn(() => { steps.push('applyPlacedNote'); }),
    };
    const onPlaced = vi.fn();
    const outcome = openPlaceInBook({ editorSession, onPlaced });
    await findLoadedDialog();
    chooseOption(/Kitchen/);
    await waitForPlaceEnabled();
    expect(steps).toEqual([]);
    fireEvent.click(primaryButton('Place in book'));

    await expect(outcome).resolves.toEqual({ kind: 'placed', result: placed, andNext: false });
    expect(steps).toEqual(['saveDraftFirst', 'hold', 'place_note', 'applyPlacedNote', 'release']);
    expect(editorSession.applyPlacedNote).toHaveBeenCalledWith(placed.note);
    expect(onPlaced).toHaveBeenCalledWith(placed);
  });

  it('places nothing and stays open when the draft could not be saved', async () => {
    installFakeBackend();
    const editorSession: PlacementEditorSession = {
      saveDraftFirst: vi.fn(async () => false),
      runExclusive: vi.fn(async (work) => work()) as PlacementEditorSession['runExclusive'],
      applyPlacedNote: vi.fn(),
    };
    openPlaceInBook({ editorSession });
    await findLoadedDialog();
    chooseOption(/Kitchen/);
    await waitForPlaceEnabled();
    fireEvent.click(primaryButton('Place in book'));

    expect((await screen.findByRole('alert')).textContent).toMatch(/could not be saved/);
    expect(writeCommandsInvoked()).toEqual([]);
    expect(editorSession.runExclusive).not.toHaveBeenCalled();
    expect(screen.getByRole('dialog', { name: 'Place in book' })).toBeTruthy();
  });

  it('shows a failed placement inline and keeps the dialog open', async () => {
    installFakeBackend({ place_note: () => { throw new Error('anchor was trashed'); } });
    openPlaceInBook();
    await findLoadedDialog();
    chooseOption(/Kitchen/);
    await waitForPlaceEnabled();
    fireEvent.click(primaryButton('Place in book'));
    expect((await screen.findByRole('alert')).textContent).toMatch(/anchor was trashed/);
    expect(screen.getByRole('dialog', { name: 'Place in book' })).toBeTruthy();
  });

  it('reports successors that could not move', async () => {
    installFakeBackend({ place_note: () => placeNoteResultFixture({ warnings: ['Pantry is locked and stayed put.'] }) });
    const outcome = openPlaceInBook();
    await findLoadedDialog();
    chooseOption(/Kitchen/);
    await waitForPlaceEnabled();
    fireEvent.click(primaryButton('Place in book'));
    await outcome;
    const toast = useToastStore.getState().queuedToasts.at(-1);
    expect(toast?.kind).toBe('error');
    expect(toast?.detail).toBe('Pantry is locked and stayed put.');
  });

  it('offers Place and next when asked', async () => {
    installFakeBackend();
    const outcome = openPlaceInBook({ offerPlaceAndNext: true });
    await findLoadedDialog();
    chooseOption(/Kitchen/);
    await waitForPlaceEnabled('Place and next');
    fireEvent.click(primaryButton('Place and next'));
    expect(await outcome).toMatchObject({ kind: 'placed', andNext: true });
  });

  it('lists only existing categories under Heading', async () => {
    installFakeBackend();
    openPlaceInBook();
    await findLoadedDialog();
    fireEvent.change(screen.getByLabelText('Place'), { target: { value: 'under_category' } });
    const headingOptions = Array.from((screen.getByLabelText('Heading') as HTMLSelectElement).options).map((option) => option.value);
    expect(headingOptions).toEqual(['', 'house', 'garden']);
  });

  it('titles the dialog Move in book for a note already in the book', async () => {
    installFakeBackend({}, noteFixture(PLACED_NOTE_ID, 'Boiler', { prior: { target: { note: 'n-hall' }, kind: 'new_paragraph' } }));
    openPlaceInBook();
    await findLoadedDialog('Move in book');
    expect(screen.getByRole('button', { name: 'Remove from book…' })).toBeTruthy();
  });

  it('moves the target with arrow keys from the filter box', async () => {
    const restorePointer = stubPointerMediaQuery(true);
    onTestFinished(restorePointer);
    installFakeBackend();
    openPlaceInBook();
    await findLoadedDialog();
    const filter = screen.getByRole('combobox', { name: 'After which note' });
    await waitFor(() => expect(document.activeElement).toBe(filter));
    fireEvent.keyDown(filter, { key: 'ArrowDown' });
    fireEvent.keyDown(filter, { key: 'ArrowDown' });
    const selected = screen.getAllByRole('option').find((option) => option.getAttribute('aria-selected') === 'true');
    expect(selected?.textContent).toBe('Kitchen');
    expect(filter.getAttribute('aria-activedescendant')).toBe(selected?.id);

    fireEvent.change(filter, { target: { value: 'raised' } });
    const listbox = screen.getByRole('listbox', { name: 'Notes to place after' });
    expect(within(listbox).getAllByRole('option').map((option) => option.textContent)).toEqual(['Raised beds']);
  });
});
