// Opening a tracked book by its folder path. The launcher and Search's "Open in that book" share
// this one path, so both surface the same open-time notices the person has to act on.

import { api } from './api';
import { showToast } from './toastStore';
import type { BookInfo } from '../types';

function missingBookFilesMessage(info: BookInfo): string {
  const missingFiles = info.open_warning?.missing_reserved_files.join(', ') ?? '';
  return `This folder is missing ${missingFiles}, so it may not be a Syllepsis book.`;
}

/** Opens the book in the backend and toasts its open-time notices. The caller hands the returned
 * info to `setBook`; a rejection leaves the previously open book open (the backend swaps only on
 * success). */
export async function openBookAtPathWithNotices(path: string): Promise<BookInfo> {
  const info = await api.openBook(path);
  if (info.open_warning) {
    // Sticky: the book opens anyway, and the user should see why it may look empty.
    showToast({ kind: 'info', sticky: true, message: `${missingBookFilesMessage(info)} Opening with in-memory defaults.` });
  }
  // Open-time maintenance the user must act on (e.g. a trash purge refused by a bad delay).
  if (info.sync_notice) {
    showToast({ kind: 'info', sticky: true, message: info.sync_notice });
  }
  return info;
}
