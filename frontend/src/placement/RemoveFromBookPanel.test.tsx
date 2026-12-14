import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { NoteRemovalPreview, RemovalScope } from '../types/placement';
import {
  PLACED_NOTE_ID, installFakeBackend, invokedArgs, noteFixture, openPlaceInBook, primaryButton,
  removalPreviewFixture, renderPlaceInBookHost, resetPlaceInBookStore, writeCommandsInvoked,
} from './placeInBookTestHarness';
import type { PlacementEditorSession } from './placeInBookTypes';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: () => false }));

const IN_BOOK_NOTE = noteFixture(PLACED_NOTE_ID, 'Boiler', { prior: { target: { note: 'n-hall' }, kind: 'new_paragraph' } });

const PREVIEW_BY_SCOPE: Record<RemovalScope, NoteRemovalPreview> = {
  only_this_note: removalPreviewFixture({
    leaving_book: [{ id: PLACED_NOTE_ID, title: 'Boiler' }],
    reattached: [{ note: { id: 'n-pantry', title: 'Pantry' }, now_after: { id: 'n-hall', title: 'Hallway' }, chapter_path: ['House'] }],
    hidden_reattached_note_count: 2,
  }),
  this_note_and_following_in_chapter: removalPreviewFixture({
    leaving_book: [{ id: PLACED_NOTE_ID, title: 'Boiler' }, { id: 'n-pantry', title: 'Pantry' }],
  }),
};

function installRemovalBackend() {
  installFakeBackend({
    preview_note_removal: (args) => PREVIEW_BY_SCOPE[args.scope as RemovalScope],
  }, IN_BOOK_NOTE);
}

async function leavingNames() {
  const list = await screen.findByRole('list', { name: 'Notes leaving the book' });
  return within(list).getAllByRole('listitem').map((item) => item.textContent);
}

async function waitForRemoveEnabled() {
  await waitFor(() => expect((primaryButton('Remove from book') as HTMLButtonElement).disabled).toBe(false));
}

describe('Remove from book', () => {
  beforeEach(() => {
    renderPlaceInBookHost();
  });

  afterEach(() => {
    cleanup();
    resetPlaceInBookStore();
  });

  it('removes only this note and previews the re-attachments', async () => {
    installRemovalBackend();
    const outcome = openPlaceInBook({ initialMode: 'remove' });
    await screen.findByRole('dialog', { name: 'Remove from book' });
    expect(screen.getByText('Nothing is deleted; removed notes return to the Notebox.')).toBeTruthy();
    expect(await leavingNames()).toEqual(['Boiler']);
    expect(screen.getByText(/Pantry — now after Hallway \(House\)/)).toBeTruthy();
    expect(screen.getByText('2 notes Book View does not show are re-attached too.')).toBeTruthy();
    expect(writeCommandsInvoked()).toEqual([]);

    await waitForRemoveEnabled();
    fireEvent.click(primaryButton('Remove from book'));
    expect(await outcome).toMatchObject({ kind: 'removed' });
    expect(invokedArgs('remove_note_from_book')).toEqual([{ id: PLACED_NOTE_ID, scope: 'only_this_note' }]);
  });

  it('removes the note and the rest of its chapter when that scope is chosen', async () => {
    installRemovalBackend();
    const outcome = openPlaceInBook({ initialMode: 'remove' });
    await screen.findByRole('dialog', { name: 'Remove from book' });
    await leavingNames();
    fireEvent.click(screen.getByRole('radio', { name: /This note and everything after it in its chapter/ }));
    await waitFor(async () => expect(await leavingNames()).toEqual(['Boiler', 'Pantry']));
    expect(invokedArgs('preview_note_removal').at(-1)).toEqual({ id: PLACED_NOTE_ID, scope: 'this_note_and_following_in_chapter' });
    expect(writeCommandsInvoked()).toEqual([]);

    await waitForRemoveEnabled();
    fireEvent.click(primaryButton('Remove from book'));
    await outcome;
    expect(invokedArgs('remove_note_from_book')).toEqual([{ id: PLACED_NOTE_ID, scope: 'this_note_and_following_in_chapter' }]);
  });

  it('is reached from Move in book, and Cancel writes nothing', async () => {
    installRemovalBackend();
    const outcome = openPlaceInBook();
    await screen.findByRole('dialog', { name: 'Move in book' });
    fireEvent.click(await screen.findByRole('button', { name: 'Remove from book…' }));
    await screen.findByRole('dialog', { name: 'Remove from book' });
    await leavingNames();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await expect(outcome).resolves.toEqual({ kind: 'cancelled' });
    expect(writeCommandsInvoked()).toEqual([]);
  });

  it('disables the primary button on a refused removal', async () => {
    installFakeBackend({
      preview_note_removal: () => removalPreviewFixture({ refusal_reason: 'The note is locked.' }),
    }, IN_BOOK_NOTE);
    openPlaceInBook({ initialMode: 'remove' });
    await screen.findByText('The note is locked.');
    expect((primaryButton('Remove from book') as HTMLButtonElement).disabled).toBe(true);
  });

  it('with an editor session applies the note as saved after removal, inside the hold', async () => {
    const steps: string[] = [];
    const removedNote = noteFixture(PLACED_NOTE_ID, 'Boiler');
    let noteReads = 0;
    installFakeBackend({
      get_note: () => (noteReads++ === 0 ? IN_BOOK_NOTE : removedNote),
      preview_note_removal: (args) => PREVIEW_BY_SCOPE[args.scope as RemovalScope],
      remove_note_from_book: () => {
        steps.push('remove');
        return { saved_note_ids: [PLACED_NOTE_ID], removed_note_ids: [PLACED_NOTE_ID], warnings: [] };
      },
    });
    const editorSession: PlacementEditorSession = {
      saveDraftFirst: vi.fn(async () => { steps.push('save'); return true; }),
      runExclusive: vi.fn(async (work) => {
        steps.push('hold');
        try { return await work(); } finally { steps.push('release'); }
      }) as PlacementEditorSession['runExclusive'],
      applyPlacedNote: vi.fn(() => { steps.push('apply'); }),
    };
    const outcome = openPlaceInBook({ initialMode: 'remove', editorSession });
    await leavingNames();
    await waitForRemoveEnabled();
    fireEvent.click(primaryButton('Remove from book'));
    await outcome;
    expect(steps).toEqual(['save', 'hold', 'remove', 'apply', 'release']);
    expect(editorSession.applyPlacedNote).toHaveBeenCalledWith(removedNote);
  });
});
