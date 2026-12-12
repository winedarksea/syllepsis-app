// Notebox row actions against the real "Place in book" dialog and a fake backend: Place… opens the
// dialog pre-filled and writes nothing until its button; Add category writes only the category;
// every not-in-book row can be placed by hand.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { dropHeldListView } from '../lib/heldListViewStore';
import { useStore } from '../lib/store';
import { useToastStore } from '../lib/toastStore';
import { PlaceInBookDialogHost } from '../placement/PlaceInBookDialogHost';
import {
  PLACED_NOTE_ID, categoryFixture, findLoadedDialog, installFakeBackend, invokedArgs, invokedCommands,
  noteFixture, primaryButton, resetPlaceInBookStore, setStoreCategories, writeCommandsInvoked,
} from '../placement/placeInBookTestHarness';
import type { BookInfo, NoteDto } from '../types';
import type { PlacementSuggestions } from '../types/placement';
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
function installNoteboxBackend(suggestion: PlacementSuggestions | null, extraHandlers: Record<string, (args: Record<string, unknown>) => unknown> = {}) {
  installFakeBackend({
    list_notes: (args) => (args.visibility === 'active' ? [NOT_IN_BOOK_NOTE] : []),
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

beforeEach(() => {
  dropHeldListView();
  useStore.setState({ view: 'unsorted', book: { path: '/books/open' } as BookInfo, editingNoteId: null });
  setStoreCategories([categoryFixture('house', 'House'), categoryFixture('garden', 'Garden')]);
});

afterEach(() => {
  cleanup();
  resetPlaceInBookStore();
  useToastStore.getState().dismissAllToasts();
});

describe('Notebox placement actions', () => {
  it('Place… opens the dialog pre-filled with the suggestion and places only on its button', async () => {
    installNoteboxBackend(ANCHOR_AND_CATEGORY);
    renderNotebox();

    const strip = await waitFor(() => within(boilerRow()).getByRole('group', { name: 'Place Boiler' }));
    expect(await within(strip).findByText('Raised beds')).toBeTruthy();
    expect(strip.textContent).toContain('After Raised beds');
    expect(within(strip).queryByRole('button', { name: 'Add category' })).toBeNull();
    fireEvent.click(within(strip).getByRole('button', { name: 'Place…' }));

    await findLoadedDialog('Place in book');
    expect((screen.getByRole('checkbox', { name: /Also add category Garden/ }) as HTMLInputElement).checked).toBe(true);
    expect(screen.getAllByRole('option', { name: /Raised beds/ })[0].getAttribute('aria-selected')).toBe('true');
    expect(writeCommandsInvoked()).toEqual([]);

    await waitFor(() => expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(primaryButton('Place in book'));

    // The placed row stays where it was (now "In book", without actions) until the list changes.
    await waitFor(() => expect(within(boilerRow()).getByText('In book')).toBeTruthy());
    expect(within(boilerRow()).queryByRole('group', { name: 'Place Boiler' })).toBeNull();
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
    fireEvent.click(await screen.findByRole('button', { name: 'Place…' }));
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

    fireEvent.click(await screen.findByRole('button', { name: 'Add category' }));

    await waitFor(() => expect(within(boilerRow()).getByText('#garden')).toBeTruthy());
    expect(invokedArgs('add_note_category')).toEqual([{ id: PLACED_NOTE_ID, category: 'garden' }]);
    expect(writeCommandsInvoked()).toEqual(['add_note_category']);
    expect(screen.queryByRole('dialog')).toBeNull();
    // The suggestion is used up; the row still offers manual placement.
    expect(within(boilerRow()).queryByRole('button', { name: 'Add category' })).toBeNull();
    expect(within(boilerRow()).getByRole('button', { name: 'Place in book…' })).toBeTruthy();
  });

  it('keeps a row given a category in the Uncategorized scope until the scope changes', async () => {
    const tagged: NoteDto = { ...NOT_IN_BOOK_NOTE, categories: ['garden'] };
    installNoteboxBackend(CATEGORY_ONLY, { add_note_category: () => tagged });
    renderNotebox();
    await screen.findByRole('button', { name: 'Add category' });
    fireEvent.click(screen.getByRole('button', { name: /^Showing: Not in book/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Uncategorized' }));

    fireEvent.click(within(boilerRow()).getByRole('button', { name: 'Add category' }));
    await waitFor(() => expect(within(boilerRow()).getByText('#garden')).toBeTruthy());
    expect(within(boilerRow()).getByRole('button', { name: 'Place in book…' })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /^Showing: Uncategorized/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'All notes' }));
    fireEvent.click(screen.getByRole('button', { name: /^Showing: All notes/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Uncategorized' }));
    expect(screen.queryByText('Boiler', { selector: '.list-row__title' })).toBeNull();
    expect(screen.getByText('Every note has a category')).toBeTruthy();
  });

  it('places by hand when there is no suggestion, and Cancel writes nothing', async () => {
    installNoteboxBackend(null);
    renderNotebox();

    const placeByHand = await screen.findByRole('button', { name: 'Place in book…' });
    fireEvent.click(placeByHand);
    await findLoadedDialog('Place in book');
    expect(screen.queryByRole('checkbox', { name: /Also add category/ })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(writeCommandsInvoked()).toEqual([]);
    expect(boilerRow()).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Place in book…' }));
    await findLoadedDialog('Place in book');
    fireEvent.click(screen.getAllByRole('option', { name: /Kitchen/ })[0]);
    await waitFor(() => expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(primaryButton('Place in book'));

    await waitFor(() => expect(within(boilerRow()).getByText('In book')).toBeTruthy());
    expect(invokedArgs('place_note')).toEqual([{
      id: PLACED_NOTE_ID,
      target: { kind: 'after_note', after_id: 'n-kitchen', join: 'new_paragraph' },
      addCategory: null,
    }]);
  });
});
