import { beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { BookCoverPanel } from './BookCoverPanel';
import { useBookCoverStore } from '../../lib/bookCoverStore';
import { useStore } from '../../lib/store';
import type { BookInfo } from '../../types';

const mocks = vi.hoisted(() => ({
  getBookCover: vi.fn(async (_bookId: string): Promise<string | null> => null),
  setBookCover: vi.fn(async (_bookId: string, cover: string | null) => cover?.trim() || null),
}));

vi.mock('../../lib/api', () => ({
  api: { getBookCover: mocks.getBookCover, setBookCover: mocks.setBookCover },
}));

const BOOK: BookInfo = { name: 'Field Book', path: '/books/field', book_id: 'book-1', open_warning: null };

function renderPanel() {
  const onNotice = vi.fn();
  const onError = vi.fn();
  render(<BookCoverPanel bookId="book-1" onNotice={onNotice} onError={onError} />);
  return { onNotice, onError };
}

describe('BookCoverPanel', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
    useStore.setState({ book: BOOK });
    useBookCoverStore.setState({ bookId: null, cover: null });
  });

  it('previews a typed emoji and saves it for the open book', async () => {
    const { onNotice, onError } = renderPanel();
    const input = await screen.findByRole('textbox', { name: 'Cover emoji' });
    await waitFor(() => expect(mocks.getBookCover).toHaveBeenCalledWith('book-1'));

    fireEvent.change(input, { target: { value: ' 🌲 ' } });
    expect(screen.getByTestId('book-cover-preview').textContent).toBe('🌲');
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.setBookCover).toHaveBeenCalledWith('book-1', '🌲'));
    await waitFor(() => expect(onNotice).toHaveBeenCalledWith('Book cover saved.'));
    expect(useBookCoverStore.getState()).toEqual({ bookId: 'book-1', cover: '🌲' });
    expect(onError).not.toHaveBeenCalled();
  });

  it('shows the saved cover and clears it', async () => {
    mocks.getBookCover.mockResolvedValueOnce('📚');
    const { onNotice } = renderPanel();
    await waitFor(() => expect((screen.getByRole('textbox', { name: 'Cover emoji' }) as HTMLInputElement).value).toBe('📚'));
    expect(screen.getByTestId('book-cover-preview').textContent).toBe('📚');

    fireEvent.click(screen.getByRole('button', { name: 'Clear' }));

    await waitFor(() => expect(mocks.setBookCover).toHaveBeenCalledWith('book-1', null));
    await waitFor(() => expect(onNotice).toHaveBeenCalledWith('Book cover cleared.'));
    expect((screen.getByRole('textbox', { name: 'Cover emoji' }) as HTMLInputElement).value).toBe('');
    expect(screen.queryByTestId('book-cover-preview')).toBeNull();
    expect(useBookCoverStore.getState().cover).toBeNull();
  });

  it('reports a rejected cover without changing the saved one', async () => {
    mocks.setBookCover.mockRejectedValueOnce('the book cover must be a single emoji');
    const { onError } = renderPanel();
    await waitFor(() => expect(mocks.getBookCover).toHaveBeenCalledWith('book-1'));

    fireEvent.change(screen.getByRole('textbox', { name: 'Cover emoji' }), { target: { value: 'cover.png' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(onError).toHaveBeenCalledWith('the book cover must be a single emoji'));
    expect(useBookCoverStore.getState().cover).toBeNull();
  });
});
