import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CreateBookWizard } from './bookWizards';
import { PLATFORM_BOOKS_FOLDER_NOTICE } from './BookParentFolderField';
import { resetPlatformBooksFolderCache } from './lib/platformBooksFolder';

const apiMocks = vi.hoisted(() => ({
  platformBooksFolder: vi.fn(),
  createBookInParent: vi.fn(),
}));
const dialogMocks = vi.hoisted(() => ({ openDialog: vi.fn() }));

vi.mock('./lib/api', () => ({ api: apiMocks }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: dialogMocks.openDialog }));

const ANDROID_BOOKS_FOLDER = '/data/user/0/com.syllepsis.app/books';

function renderWizard() {
  const onCreated = vi.fn(() => Promise.resolve());
  render(<CreateBookWizard onCancel={vi.fn()} onCreated={onCreated} onError={vi.fn()} />);
  return { onCreated };
}

describe('book parent folder', () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
    resetPlatformBooksFolderCache();
  });

  it('on a phone, creates the book in the app books folder without a folder picker', async () => {
    apiMocks.platformBooksFolder.mockResolvedValue(ANDROID_BOOKS_FOLDER);
    apiMocks.createBookInParent.mockResolvedValue({ path: `${ANDROID_BOOKS_FOLDER}/trip`, name: 'Trip' });
    const { onCreated } = renderWizard();

    expect(await screen.findByText(PLATFORM_BOOKS_FOLDER_NOTICE)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Choose...' })).toBeNull();
    fireEvent.change(screen.getByLabelText('Book name'), { target: { value: 'Trip' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create Book' }));

    await waitFor(() => expect(onCreated).toHaveBeenCalled());
    expect(apiMocks.createBookInParent).toHaveBeenCalledWith(ANDROID_BOOKS_FOLDER, 'Trip', 'en', undefined);
    expect(dialogMocks.openDialog).not.toHaveBeenCalled();
  });

  it('on desktop, keeps the folder picker', async () => {
    apiMocks.platformBooksFolder.mockResolvedValue(null);
    renderWizard();
    const choose = await screen.findByRole('button', { name: 'Choose...' });
    await waitFor(() => expect((choose as HTMLButtonElement).disabled).toBe(false));
    expect(screen.queryByText(PLATFORM_BOOKS_FOLDER_NOTICE)).toBeNull();
  });
});
