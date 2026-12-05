// Result of deleting the open notebook, worded for the person who asked for it.
//
// Shown in a native dialog that is awaited *before* `closeBook()`: closing unmounts the whole book
// shell (Settings included), so an in-page notice set afterwards was never seen, and cloud-cleanup
// failures (managed data left behind in the user's cloud) went unreported.

import { message as showMessageDialog } from '@tauri-apps/plugin-dialog';
import type { DeleteCurrentBookReport } from '../../types';

export interface DeletedBookOutcome {
  cloudCleanupFailed: boolean;
  text: string;
}

function pluralProviders(count: number): string {
  return `${count} provider${count === 1 ? '' : 's'}`;
}

export function describeDeletedBookOutcome(report: DeleteCurrentBookReport): DeletedBookOutcome {
  const failures = report.cloud_cleanup.filter((outcome) => outcome.error);
  if (failures.length > 0) {
    const failureText = failures.map((failure) => `${failure.provider}: ${failure.error}`).join(' | ');
    return {
      cloudCleanupFailed: true,
      text: `Deleted "${report.book_name}" locally. Cloud cleanup failed for ${pluralProviders(failures.length)}: ${failureText}`,
    };
  }
  const successful = report.cloud_cleanup.filter((outcome) => outcome.attempted).length;
  return {
    cloudCleanupFailed: false,
    text: successful > 0
      ? `Deleted "${report.book_name}". Cloud cleanup completed for ${pluralProviders(successful)}.`
      : `Deleted "${report.book_name}".`,
  };
}

/** Show the outcome and wait for the person to dismiss it, then run `closeBook`. */
export async function announceDeletedBookThenClose(
  report: DeleteCurrentBookReport,
  closeBook: () => void,
): Promise<void> {
  const outcome = describeDeletedBookOutcome(report);
  try {
    await showMessageDialog(outcome.text, {
      title: outcome.cloudCleanupFailed ? 'Notebook deleted, cloud cleanup failed' : 'Notebook deleted',
      kind: outcome.cloudCleanupFailed ? 'error' : 'info',
    });
  } catch (error) {
    // The notebook is already gone on disk and closed in the backend, so the shell must close
    // regardless; log so a broken dialog plugin is visible in the console.
    console.error('could not show the notebook deletion result:', error, outcome.text);
  } finally {
    closeBook();
  }
}
