import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { StyleCardsView } from './StyleCardsView';
import type { StyleCard } from '../types';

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
  fireEvent.click(screen.getByRole('button', { name: 'Edit' }));
}

beforeEach(() => {
  apiMocks.listStyleCards.mockResolvedValue([userCard('user-a', 'Card A'), userCard('user-b', 'Card B')]);
  apiMocks.saveStyleCard.mockImplementation(async (card: StyleCard) => ({ ...card, id: card.id || 'user-new' }));
  apiMocks.deleteStyleCard.mockResolvedValue(undefined);
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

describe('StyleCardsView editor', () => {
  it('+ New while editing card A opens a blank card instead of overwriting card A', async () => {
    const confirmSpy = vi.spyOn(window, 'confirm').mockReturnValue(true);
    render(<StyleCardsView />);

    await openCardForEditing('Card A');
    fireEvent.change(nameInput(), { target: { value: 'Card A edited' } });
    fireEvent.click(screen.getByRole('button', { name: '+ New' }));

    expect(confirmSpy).toHaveBeenCalledTimes(1);
    expect(nameInput().value).toBe('');
    expect(screen.getByText('New style card')).toBeTruthy();

    fireEvent.change(nameInput(), { target: { value: 'Fresh' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(apiMocks.saveStyleCard).toHaveBeenCalledTimes(1));
    expect(apiMocks.saveStyleCard.mock.calls[0][0]).toMatchObject({ id: '', name: 'Fresh' });
  });

  it('switching to another card with unsaved edits keeps the editor when the user declines', async () => {
    const confirmSpy = vi.spyOn(window, 'confirm').mockReturnValue(false);
    render(<StyleCardsView />);

    await openCardForEditing('Card A');
    fireEvent.change(nameInput(), { target: { value: 'Card A edited' } });
    fireEvent.click(screen.getByRole('button', { name: /Card B/ }));

    expect(confirmSpy).toHaveBeenCalledTimes(1);
    expect(nameInput().value).toBe('Card A edited');
    expect(apiMocks.saveStyleCard).not.toHaveBeenCalled();
  });

  it('switching to another card with unsaved edits discards the draft when the user confirms', async () => {
    const confirmSpy = vi.spyOn(window, 'confirm').mockReturnValue(true);
    render(<StyleCardsView />);

    await openCardForEditing('Card A');
    fireEvent.change(nameInput(), { target: { value: 'Card A edited' } });
    fireEvent.click(screen.getByRole('button', { name: /Card B/ }));

    expect(confirmSpy).toHaveBeenCalledTimes(1);
    expect(screen.queryByPlaceholderText(NAME_PLACEHOLDER)).toBeNull();
    expect(screen.getByRole('heading', { name: 'Card B' })).toBeTruthy();
  });

  it('switching cards without edits does not prompt', async () => {
    const confirmSpy = vi.spyOn(window, 'confirm').mockReturnValue(true);
    render(<StyleCardsView />);

    await openCardForEditing('Card A');
    fireEvent.click(screen.getByRole('button', { name: /Card B/ }));

    expect(confirmSpy).not.toHaveBeenCalled();
    expect(screen.getByRole('heading', { name: 'Card B' })).toBeTruthy();
  });
});
