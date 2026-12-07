import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { StyleCardsView } from './StyleCardsView';
import { answerConfirmDialog, queryConfirmDialog, renderConfirmDialogHost } from '../components/confirmDialogTestHelpers';
import type { BookInfo, StyleCard } from '../types';
import { useStore } from '../lib/store';
import { takeUnsavedStyleCardDraft } from '../lib/styleCardDraftStash';

const apiMocks = vi.hoisted(() => ({
  listStyleCards: vi.fn(),
  saveStyleCard: vi.fn(),
  deleteStyleCard: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));

const NAME_PLACEHOLDER = 'e.g., Shakespearean Narrator, TED Talk, Administrative Email';

function userCard(id: string, name: string): StyleCard {
  return {
    id,
    version: 1,
    name,
    short_description: '',
    verbosity: 'standard',
    perspective: 'first_person_singular',
    reading_level: 'accessible',
    voice: 'active',
    patterns: [],
    exemplars: [],
    source_urls: [],
  };
}

function nameInput(): HTMLInputElement {
  return screen.getByPlaceholderText(NAME_PLACEHOLDER) as HTMLInputElement;
}

async function openCardForEditing(cardName: string) {
  fireEvent.click(await screen.findByRole('button', { name: new RegExp(cardName) }));
  fireEvent.click(await screen.findByRole('button', { name: 'Edit' }));
}

beforeEach(() => {
  apiMocks.listStyleCards.mockResolvedValue([userCard('user-a', 'Card A'), userCard('user-b', 'Card B')]);
  apiMocks.saveStyleCard.mockImplementation(async (card: StyleCard) => ({ ...card, id: card.id || 'user-new' }));
  apiMocks.deleteStyleCard.mockResolvedValue(undefined);
  renderConfirmDialogHost();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

describe('StyleCardsView editor', () => {
  it('+ New while editing card A opens a blank card instead of overwriting card A', async () => {
    render(<StyleCardsView />);

    await openCardForEditing('Card A');
    fireEvent.change(nameInput(), { target: { value: 'Card A edited' } });
    fireEvent.click(screen.getByRole('button', { name: '+ New' }));

    expect(await answerConfirmDialog(true)).toBe('Discard unsaved changes to this style card?');
    expect(await screen.findByText('New style card')).toBeTruthy();
    expect(nameInput().value).toBe('');

    fireEvent.change(nameInput(), { target: { value: 'Fresh' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(apiMocks.saveStyleCard).toHaveBeenCalledTimes(1));
    expect(apiMocks.saveStyleCard.mock.calls[0][0]).toMatchObject({ id: '', name: 'Fresh' });
  });

  it('switching to another card with unsaved edits keeps the editor when the user declines', async () => {
    render(<StyleCardsView />);

    await openCardForEditing('Card A');
    fireEvent.change(nameInput(), { target: { value: 'Card A edited' } });
    fireEvent.click(screen.getByRole('button', { name: /Card B/ }));

    await answerConfirmDialog(false);
    expect(nameInput().value).toBe('Card A edited');
    expect(apiMocks.saveStyleCard).not.toHaveBeenCalled();
  });

  it('switching to another card with unsaved edits discards the draft when the user confirms', async () => {
    render(<StyleCardsView />);

    await openCardForEditing('Card A');
    fireEvent.change(nameInput(), { target: { value: 'Card A edited' } });
    fireEvent.click(screen.getByRole('button', { name: /Card B/ }));

    await answerConfirmDialog(true);
    expect(await screen.findByRole('heading', { name: 'Card B' })).toBeTruthy();
    expect(screen.queryByPlaceholderText(NAME_PLACEHOLDER)).toBeNull();
  });

  it('switching cards without edits does not prompt', async () => {
    render(<StyleCardsView />);

    await openCardForEditing('Card A');
    fireEvent.click(screen.getByRole('button', { name: /Card B/ }));

    expect(await screen.findByRole('heading', { name: 'Card B' })).toBeTruthy();
    expect(queryConfirmDialog()).toBeNull();
  });

  it('returns from a card to the vertical list and restores focus to that card', async () => {
    render(<StyleCardsView />);

    const cardButton = await screen.findByRole('button', { name: /Card A/i });
    fireEvent.click(cardButton);
    expect(await screen.findByRole('heading', { name: 'Card A' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Back to Style Cards/i }));

    await waitFor(() => expect(document.activeElement).toBe(cardButton));
    expect(screen.getByRole('button', { name: /Card A/i })).toBeTruthy();
  });

  it('protects an edited draft when returning to the card list', async () => {
    render(<StyleCardsView />);

    await openCardForEditing('Card A');
    fireEvent.change(nameInput(), { target: { value: 'Unsaved card name' } });
    fireEvent.click(screen.getByRole('button', { name: /Back to Style Cards/i }));

    expect(await answerConfirmDialog(false)).toBe('Discard unsaved changes to this style card?');
    expect(nameInput().value).toBe('Unsaved card name');
    expect(apiMocks.saveStyleCard).not.toHaveBeenCalled();
  });
});

describe('StyleCardsView unsaved draft across view changes', () => {
  // The view only stashes drafts for an open book.
  function openBook(path: string) {
    useStore.setState({ book: { path, name: path } as BookInfo });
  }

  // Unmounting a still-dirty editor stashes its draft again; drain it so tests stay independent.
  afterEach(() => {
    cleanup();
    takeUnsavedStyleCardDraft('/books/a');
    useStore.setState({ book: null });
  });

  it('restores an unsaved draft when the user comes back after leaving through the sidebar', async () => {
    openBook('/books/a');
    const { unmount } = render(<StyleCardsView />);
    await openCardForEditing('Card A');
    fireEvent.change(nameInput(), { target: { value: 'Card A edited' } });
    unmount();

    render(<StyleCardsView />);
    expect(await screen.findByText('Edit style card')).toBeTruthy();
    expect(nameInput().value).toBe('Card A edited');
    expect(apiMocks.saveStyleCard).not.toHaveBeenCalled();
  });

  it('does not carry a draft into a different book', async () => {
    openBook('/books/a');
    const { unmount } = render(<StyleCardsView />);
    await openCardForEditing('Card A');
    fireEvent.change(nameInput(), { target: { value: 'Card A edited' } });
    unmount();

    openBook('/books/b');
    render(<StyleCardsView />);
    expect(await screen.findByText('Select a style card or create a new one.')).toBeTruthy();
    expect(screen.queryByPlaceholderText(NAME_PLACEHOLDER)).toBeNull();
  });
});
