// Decision first: with a target the dialog leads with the preview and keeps every text field
// unfocused; "Change location" is the path into the picker and its filter.

import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { dispatchBackPress, resetBackLayersForTests } from '../lib/backLayers';
import { useToastStore } from '../lib/toastStore';
import type { PlacementSuggestions } from '../types/placement';
import {
  PLACED_NOTE_ID, categoryFixture, findLoadedDialog, installFakeBackend, invokedArgs, openPlaceInBook,
  placementPreviewFixture, primaryButton, renderPlaceInBookHost, resetPlaceInBookStore, setStoreCategories,
  stubPointerMediaQuery, writeCommandsInvoked,
} from './placeInBookTestHarness';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: () => false }));

const BEDS_SUGGESTION: PlacementSuggestions = {
  note_id: PLACED_NOTE_ID,
  anchors: [{
    note_id: 'n-beds', title: 'Raised beds', summary: '', body_first_line: '', chapter_path: ['Garden'], similarity: 0.8,
  }],
  category: null,
};

function filterBox() {
  return screen.queryByRole('combobox', { name: 'After which note' });
}

async function waitForPrimaryEnabled(name: string) {
  await waitFor(() => expect((primaryButton(name) as HTMLButtonElement).disabled).toBe(false));
}

describe('PlaceInBookDialog decision first', () => {
  let restorePointer: () => void = () => {};

  beforeEach(() => {
    setStoreCategories([categoryFixture('house', 'House'), categoryFixture('garden', 'Garden')]);
    renderPlaceInBookHost();
  });

  afterEach(() => {
    cleanup();
    restorePointer();
    restorePointer = () => {};
    resetPlaceInBookStore();
    resetBackLayersForTests();
    useToastStore.getState().dismissAllToasts();
  });

  it('opens on the preview with a suggested anchor and focuses the heading, not a field', async () => {
    restorePointer = stubPointerMediaQuery(false);
    installFakeBackend();
    openPlaceInBook({ suggestion: BEDS_SUGGESTION });
    const dialog = await findLoadedDialog();

    expect(filterBox()).toBeNull();
    expect(document.activeElement).toBe(within(dialog).getByRole('heading', { name: 'Place in book' }));
    expect(await within(dialog).findByText('Pantry')).toBeTruthy();
    expect(invokedArgs('preview_note_placement')[0].target).toEqual({ kind: 'after_note', after_id: 'n-beds', join: 'new_paragraph' });
    await waitForPrimaryEnabled('Place in book');
  });

  it('Change location opens the picker and its filter; a tap folds back to the preview', async () => {
    restorePointer = stubPointerMediaQuery(false);
    installFakeBackend();
    openPlaceInBook({ suggestion: BEDS_SUGGESTION });
    await findLoadedDialog();

    fireEvent.click(screen.getByRole('button', { name: 'Change location' }));
    const filter = filterBox();
    expect(filter).not.toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(filter));

    fireEvent.click(screen.getAllByRole('option', { name: /Kitchen/ })[0]);
    expect(filterBox()).toBeNull();
    const changeLocation = screen.getByRole('button', { name: 'Change location' });
    await waitFor(() => expect(document.activeElement).toBe(changeLocation));
    await waitFor(() => expect(invokedArgs('preview_note_placement').at(-1)?.target)
      .toEqual({ kind: 'after_note', after_id: 'n-kitchen', join: 'new_paragraph' }));
    expect(writeCommandsInvoked()).toEqual([]);
  });

  it('arrow keys move the choice without folding; Enter folds', async () => {
    restorePointer = stubPointerMediaQuery(false);
    installFakeBackend();
    openPlaceInBook({ suggestion: BEDS_SUGGESTION });
    await findLoadedDialog();
    fireEvent.click(screen.getByRole('button', { name: 'Change location' }));

    fireEvent.keyDown(filterBox()!, { key: 'ArrowDown' });
    expect(filterBox()).not.toBeNull();
    fireEvent.keyDown(filterBox()!, { key: 'Enter' });
    expect(filterBox()).toBeNull();
  });

  it('without a target shows the picker but leaves the filter unfocused on a touch screen', async () => {
    restorePointer = stubPointerMediaQuery(false);
    installFakeBackend();
    openPlaceInBook();
    const dialog = await findLoadedDialog();
    expect(filterBox()).not.toBeNull();
    expect(screen.queryByRole('button', { name: 'Change location' })).toBeNull();
    expect(document.activeElement).toBe(dialog);
  });

  it('choosing a heading folds back to the preview', async () => {
    restorePointer = stubPointerMediaQuery(false);
    installFakeBackend();
    openPlaceInBook();
    await findLoadedDialog();
    fireEvent.change(screen.getByLabelText('Place'), { target: { value: 'under_category' } });
    fireEvent.change(screen.getByLabelText('Heading'), { target: { value: 'garden' } });
    expect(screen.queryByLabelText('Heading')).toBeNull();
    expect(screen.getByRole('button', { name: 'Change location' })).toBeTruthy();
  });

  it('a refusal keeps Place and Place and next disabled in the preview-first layout', async () => {
    restorePointer = stubPointerMediaQuery(false);
    installFakeBackend({ preview_note_placement: () => placementPreviewFixture({ refusal_reason: 'That note is locked.' }) });
    openPlaceInBook({ suggestion: BEDS_SUGGESTION, offerPlaceAndNext: true });
    await findLoadedDialog();
    await screen.findByText('That note is locked.');
    expect((primaryButton('Place in book') as HTMLButtonElement).disabled).toBe(true);
    expect((primaryButton('Place and next') as HTMLButtonElement).disabled).toBe(true);
  });

  it('Android Back cancels without writing', async () => {
    restorePointer = stubPointerMediaQuery(false);
    installFakeBackend();
    const outcome = openPlaceInBook({ suggestion: BEDS_SUGGESTION });
    await findLoadedDialog();
    act(() => { dispatchBackPress(); });
    await expect(outcome).resolves.toEqual({ kind: 'cancelled' });
    expect(writeCommandsInvoked()).toEqual([]);
  });

  it('lists the last target placed after under Recently used next time', async () => {
    restorePointer = stubPointerMediaQuery(false);
    installFakeBackend();
    const firstOutcome = openPlaceInBook();
    await findLoadedDialog();
    fireEvent.click(screen.getAllByRole('option', { name: /Kitchen/ })[0]);
    await waitForPrimaryEnabled('Place in book');
    fireEvent.click(primaryButton('Place in book'));
    await firstOutcome;

    openPlaceInBook();
    await findLoadedDialog();
    const recentGroup = screen.getByRole('group', { name: 'Recently used' });
    expect(within(recentGroup).getAllByRole('option').map((option) => option.textContent)).toEqual(['KitchenHouse']);
  });
});
