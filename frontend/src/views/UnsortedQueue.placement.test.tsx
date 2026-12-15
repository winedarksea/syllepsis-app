// Notebox row actions against the real "Place in book" dialog and a fake backend: Place in book… opens the
// dialog pre-filled and writes nothing until its button; Add category writes only the category;
// every row in To place can be placed by hand, and "Place and next" walks on through the list.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { dropHeldListView } from '../lib/heldListViewStore';
import { useStore } from '../lib/store';
import { useToastStore } from '../lib/toastStore';
import { PlaceInBookDialogHost } from '../placement/PlaceInBookDialogHost';
import {
  PLACED_NOTE_ID, categoryFixture, findLoadedDialog, installFakeBackend, invokedArgs, invokedCommands,
  noteFixture, placeNoteResultFixture, primaryButton, resetPlaceInBookStore, setStoreCategories, writeCommandsInvoked,
} from '../placement/placeInBookTestHarness';
import type { BookInfo, NoteDto } from '../types';
import type { PlacementSuggestions } from '../types/placement';
import { writeNoteboxScopePreference } from './noteboxScopePreference';
import { memoryLocalStorage } from './noteboxTestFixtures';
import { UnsortedQueue } from './UnsortedQueue';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: () => false }));

const NOT_IN_BOOK_NOTE = noteFixture(PLACED_NOTE_ID, 'Boiler');
const ANCHOR_AND_CATEGORY: PlacementSuggestions = {
  note_id: PLACED_NOTE_ID,
  anchors: [{
    note_id: 'n-beds', title: 'Raised beds', summary: '', body_first_line: '', chapter_path: ['Garden'], similarity: 0.8,
  }],
  category: { name: 'garden', heading: 'Garden', similarity: 0.7 },
};
const CATEGORY_ONLY: PlacementSuggestions = { ...ANCHOR_AND_CATEGORY, anchors: [] };

/** The Notebox's own reads on top of the dialog's fake backend. */
function installNoteboxBackend(
  suggestion: PlacementSuggestions | null,
  extraHandlers: Record<string, (args: Record<string, unknown>) => unknown> = {},
  activeNotes: NoteDto[] = [NOT_IN_BOOK_NOTE],
) {
  installFakeBackend({
    list_notes: (args) => (args.visibility === 'active' ? activeNotes : []),
    get_book_config: () => ({ placement: { suggestion_batch_note_limit: 100 } }),
    placement_suggestions: () => (suggestion ? [suggestion] : []),
    sidebar_summary: () => ({ categories: [], unsorted_note_count: 0, category_note_counts: {} }),
    ...extraHandlers,
  }, NOT_IN_BOOK_NOTE);
}

function renderNotebox() {
  return render(<><UnsortedQueue /><PlaceInBookDialogHost /></>);
}

function boilerRow() {
  return screen.getByText('Boiler', { selector: '.list-row__title' }).closest('li')!;
}

const OPEN_BOOK = { path: '/books/open' } as BookInfo;
const PLACE_BOILER = 'Place Boiler in book…';

beforeEach(() => {
  dropHeldListView();
  vi.stubGlobal('localStorage', memoryLocalStorage());
  // Direct placement on every row is To place's; the other scopes keep it in the row menu.
  writeNoteboxScopePreference(OPEN_BOOK, 'to_place');
  useStore.setState({ view: 'unsorted', book: OPEN_BOOK, editingNoteId: null });
  setStoreCategories([categoryFixture('house', 'House'), categoryFixture('garden', 'Garden')]);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  resetPlaceInBookStore();
  useToastStore.getState().dismissAllToasts();
});

describe('Notebox placement actions', () => {
  it('Place in book… opens the dialog pre-filled with the suggestion and places only on its button', async () => {
    installNoteboxBackend(ANCHOR_AND_CATEGORY);
    renderNotebox();

    const footer = await waitFor(() => within(boilerRow()).getByRole('group', { name: 'Actions for Boiler' }));
    expect(await within(footer).findByText('Raised beds')).toBeTruthy();
    expect(footer.textContent).toContain('Suggested: after Raised beds');
    expect(within(footer).queryByRole('button', { name: /^Add category/ })).toBeNull();
    fireEvent.click(within(footer).getByRole('button', { name: PLACE_BOILER }));

    await findLoadedDialog('Place in book');
    expect((screen.getByRole('checkbox', { name: /Also add category Garden/ }) as HTMLInputElement).checked).toBe(true);
    // Decision first: the suggested anchor is previewed, the picker stays folded.
    expect(screen.getByRole('button', { name: 'Change location' })).toBeTruthy();
    await waitFor(() => expect(invokedArgs('preview_note_placement')[0]?.target)
      .toEqual({ kind: 'after_note', after_id: 'n-beds', join: 'new_paragraph' }));
    expect(writeCommandsInvoked()).toEqual([]);

    await waitFor(() => expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(primaryButton('Place in book'));

    // A placed note has its place, so it leaves To place at once.
    await waitFor(() => expect(screen.queryByText('Boiler', { selector: '.list-row__title' })).toBeNull());
    expect(invokedArgs('place_note')).toEqual([{
      id: PLACED_NOTE_ID,
      target: { kind: 'after_note', after_id: 'n-beds', join: 'new_paragraph' },
      addCategory: 'garden',
    }]);
    expect(writeCommandsInvoked()).toEqual(['place_note']);
    // Placing changes the not-in-book count, so the sidebar summary is read again.
    await waitFor(() => expect(invokedCommands()).toContain('sidebar_summary'));
  });

  it('declining the suggested category places without it', async () => {
    installNoteboxBackend(ANCHOR_AND_CATEGORY);
    renderNotebox();
    // The dialog takes the suggestion the row has at the click: wait until the row shows it.
    await waitFor(() => expect(boilerRow().textContent).toContain('Suggested: after Raised beds'));
    fireEvent.click(await screen.findByRole('button', { name: PLACE_BOILER }));
    await findLoadedDialog('Place in book');

    fireEvent.click(screen.getByRole('checkbox', { name: /Also add category Garden/ }));
    await waitFor(() => expect(invokedArgs('preview_note_placement').at(-1)?.addCategory).toBeNull());
    await waitFor(() => expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(primaryButton('Place in book'));

    await waitFor(() => expect(invokedArgs('place_note')).toHaveLength(1));
    expect(invokedArgs('place_note')[0].addCategory).toBeNull();
    expect(invokedCommands()).not.toContain('add_note_category');
  });

  it('Add category writes only the category and leaves the row in the list', async () => {
    const tagged: NoteDto = { ...NOT_IN_BOOK_NOTE, categories: ['garden'] };
    installNoteboxBackend(CATEGORY_ONLY, { add_note_category: () => tagged });
    renderNotebox();

    fireEvent.click(await screen.findByRole('button', { name: 'Add category Garden to Boiler' }));

    await waitFor(() => expect(within(boilerRow()).getByText('#garden')).toBeTruthy());
    expect(invokedArgs('add_note_category')).toEqual([{ id: PLACED_NOTE_ID, category: 'garden' }]);
    expect(writeCommandsInvoked()).toEqual(['add_note_category']);
    expect(screen.queryByRole('dialog')).toBeNull();
    // The suggestion is used up; the row still offers manual placement.
    expect(within(boilerRow()).queryByRole('button', { name: /^Add category/ })).toBeNull();
    expect(within(boilerRow()).getByRole('button', { name: PLACE_BOILER })).toBeTruthy();
  });

  it('keeps a row given a category in the Uncategorized scope until the scope changes', async () => {
    const tagged: NoteDto = { ...NOT_IN_BOOK_NOTE, categories: ['garden'] };
    installNoteboxBackend(CATEGORY_ONLY, {
      bulk_add_note_category: () => ({
        category: 'garden', warnings: [], notes: [{ note_id: PLACED_NOTE_ID, outcome: { kind: 'added' }, note: tagged }],
      }),
    });
    renderNotebox();
    await screen.findByRole('button', { name: 'Add category Garden to Boiler' });
    fireEvent.click(screen.getByRole('button', { name: /^Showing: To place/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Uncategorized' }));
    // Outside To place there is no suggestion, and placing is in the row menu, not on the row.
    expect(within(boilerRow()).queryByRole('button', { name: PLACE_BOILER })).toBeNull();
    expect(within(boilerRow()).queryByRole('button', { name: /^Add category/ })).toBeNull();

    fireEvent.click(within(boilerRow()).getByRole('button', { name: 'More actions for Boiler' }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Add category…' }));
    const picker = await screen.findByRole('dialog');
    fireEvent.change(within(picker).getByLabelText('Category'), { target: { value: 'garden' } });
    fireEvent.click(within(picker).getByRole('button', { name: 'Add category' }));
    await waitFor(() => expect(within(boilerRow()).getByText('#garden')).toBeTruthy());
    fireEvent.click(within(boilerRow()).getByRole('button', { name: 'More actions for Boiler' }));
    expect(screen.getByRole('menuitem', { name: 'Place in book…' })).toBeTruthy();
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });

    fireEvent.click(screen.getByRole('button', { name: /^Showing: Uncategorized/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Recent' }));
    fireEvent.click(screen.getByRole('button', { name: /^Showing: Recent/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Uncategorized' }));
    expect(screen.queryByText('Boiler', { selector: '.list-row__title' })).toBeNull();
    expect(screen.getByText('Every note has a category')).toBeTruthy();
  });

  it('places by hand when there is no suggestion, and Cancel writes nothing', async () => {
    installNoteboxBackend(null);
    renderNotebox();

    const placeByHand = await screen.findByRole('button', { name: PLACE_BOILER });
    fireEvent.click(placeByHand);
    await findLoadedDialog('Place in book');
    expect(screen.queryByRole('checkbox', { name: /Also add category/ })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(writeCommandsInvoked()).toEqual([]);
    expect(boilerRow()).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: PLACE_BOILER }));
    await findLoadedDialog('Place in book');
    fireEvent.click(screen.getAllByRole('option', { name: /Kitchen/ })[0]);
    await waitFor(() => expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(primaryButton('Place in book'));

    await waitFor(() => expect(screen.queryByText('Boiler', { selector: '.list-row__title' })).toBeNull());
    expect(invokedArgs('place_note')).toEqual([{
      id: PLACED_NOTE_ID,
      target: { kind: 'after_note', after_id: 'n-kitchen', join: 'new_paragraph' },
      addCategory: null,
    }]);
  });

  it('Place and next opens the dialog on the next row waiting for a place, skipping in-book rows', async () => {
    const placedLater = noteFixture('n-shed', 'Garden shed');
    const alreadyPlaced = noteFixture('n-porch', 'Porch', { prior: { target: { note: 'n-hall' }, kind: 'new_paragraph' } });
    const notesById = new Map([NOT_IN_BOOK_NOTE, alreadyPlaced, placedLater].map((note) => [note.id, note]));
    installNoteboxBackend(null, {
      get_note: (args) => notesById.get(args.id as string),
      place_note: (args) => ({ ...placeNoteResultFixture(), note: { ...notesById.get(args.id as string)!, sorted: true } }),
    }, [NOT_IN_BOOK_NOTE, alreadyPlaced, placedLater]);
    writeNoteboxScopePreference(OPEN_BOOK, 'recent');
    renderNotebox();

    fireEvent.click(await screen.findByRole('button', { name: 'More actions for Boiler' }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Place in book…' }));
    await findLoadedDialog('Place in book');
    fireEvent.click(screen.getAllByRole('option', { name: /Kitchen/ })[0]);
    const placeAndNext = await screen.findByRole('button', { name: 'Place and next' });
    await waitFor(() => expect((placeAndNext as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(placeAndNext);

    await waitFor(() => expect(invokedArgs('get_note').some((args) => args.id === 'n-shed')).toBe(true));
    expect(invokedArgs('place_note').map((args) => args.id)).toEqual([PLACED_NOTE_ID]);
    expect(invokedArgs('get_note').some((args) => args.id === 'n-porch')).toBe(false);
    // The last waiting row has no next one to offer.
    await findLoadedDialog('Place in book');
    expect(screen.queryByRole('button', { name: 'Place and next' })).toBeNull();
  });
});
