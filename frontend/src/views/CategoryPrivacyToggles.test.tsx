import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CategoryPrivacyToggles } from './CategoryPrivacyToggles';
import { answerConfirmDialog, queryConfirmDialog, renderConfirmDialogHost } from '../components/confirmDialogTestHelpers';
import { hideTaggedNotesConfirmMessage } from '../lib/categoryPrivacyText';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import type { Category } from '../types';

const apiMocks = vi.hoisted(() => ({
  setCategoryHidden: vi.fn(),
  setCategoryHideTaggedNotes: vi.fn(),
  categoryTaggedNoteCount: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));

const journal: Category = { name: 'journal', long_name: 'Journal', heading_level: 2 };

beforeEach(() => {
  apiMocks.setCategoryHidden.mockResolvedValue(undefined);
  apiMocks.setCategoryHideTaggedNotes.mockResolvedValue(undefined);
  apiMocks.categoryTaggedNoteCount.mockResolvedValue(7);
  renderConfirmDialogHost();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

const hideNotesBox = () => screen.getByRole('checkbox', { name: /Hide notes tagged/ });

describe('CategoryPrivacyToggles', () => {
  it('confirms with the tagged note count before hiding notes', async () => {
    const onChanged = vi.fn().mockResolvedValue(undefined);
    render(<CategoryPrivacyToggles cat={journal} onChanged={onChanged} />);

    fireEvent.click(hideNotesBox());

    const message = await answerConfirmDialog(true);
    await waitFor(() => expect(apiMocks.setCategoryHideTaggedNotes).toHaveBeenCalledWith('journal', true));
    expect(apiMocks.categoryTaggedNoteCount).toHaveBeenCalledWith('journal');
    expect(message).toBe(hideTaggedNotesConfirmMessage('journal', 7));
    expect(message).toContain('7 notes');
    expect(onChanged).toHaveBeenCalledTimes(1);
  });

  it('changes nothing when the confirm dialog is cancelled', async () => {
    const onChanged = vi.fn().mockResolvedValue(undefined);
    render(<CategoryPrivacyToggles cat={journal} onChanged={onChanged} />);

    fireEvent.click(hideNotesBox());
    await answerConfirmDialog(false);

    await waitFor(() => expect(apiMocks.categoryTaggedNoteCount).toHaveBeenCalled());
    await waitFor(() => expect((hideNotesBox() as HTMLInputElement).disabled).toBe(false));
    expect(apiMocks.setCategoryHideTaggedNotes).not.toHaveBeenCalled();
    expect(onChanged).not.toHaveBeenCalled();
  });

  it('shows tagged notes again without a confirm, and hides the category alone on its own toggle', async () => {
    const onChanged = vi.fn().mockResolvedValue(undefined);
    render(<CategoryPrivacyToggles cat={{ ...journal, hide_tagged_notes: true }} onChanged={onChanged} />);

    fireEvent.click(hideNotesBox());
    await waitFor(() => expect(apiMocks.setCategoryHideTaggedNotes).toHaveBeenCalledWith('journal', false));

    fireEvent.click(screen.getByRole('checkbox', { name: /Hide this category/ }));
    await waitFor(() => expect(apiMocks.setCategoryHidden).toHaveBeenCalledWith('journal', true));
    expect(queryConfirmDialog()).toBeNull();
    expect(apiMocks.setCategoryHideTaggedNotes).toHaveBeenCalledTimes(1);
  });
});

describe('HiddenByCategoryBadge', () => {
  it('names the hiding category and renders nothing for unhidden notes', () => {
    const { container, rerender } = render(<HiddenByCategoryBadge note={{ hidden_by_categories: [] }} />);
    expect(container.textContent).toBe('');
    rerender(<HiddenByCategoryBadge note={{ hidden_by_categories: ['journal'] }} />);
    expect(screen.getByText('Hidden by category #journal')).toBeTruthy();
  });
});
