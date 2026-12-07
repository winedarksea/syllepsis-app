// Listens for the backend's `git-exclusion-refresh-failed` event: an operation whose writes had
// already committed (import, create, sync pass) could not update the managed `.gitignore` block,
// so a terminal commit might pick up a private note. The operation itself succeeded, so this is
// shown as a workspace notice rather than an error on that operation.

import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useWorkspaceNoticeStore } from '../workspaceNoticeStore';
import type { GitExclusionRefreshFailed } from '../types';

/** Mirrors syllepsis_tauri::commands::publish::GIT_EXCLUSION_REFRESH_FAILED_EVENT. */
export const GIT_EXCLUSION_REFRESH_FAILED_EVENT = 'git-exclusion-refresh-failed';

/** Shows each refresh failure as a notice for the book it happened in (the banner only shows a
 * notice in its own book's workspace). */
export function useGitExclusionRefreshFailed() {
  const showWorkspaceNotice = useWorkspaceNoticeStore((s) => s.showWorkspaceNotice);
  useEffect(() => {
    let stopListening: (() => void) | null = null;
    let unmounted = false;
    listen<GitExclusionRefreshFailed>(GIT_EXCLUSION_REFRESH_FAILED_EVENT, (event) => {
      showWorkspaceNotice(event.payload.book_root, event.payload.message);
    })
      .then((unlisten) => { if (unmounted) unlisten(); else stopListening = unlisten; })
      // No Tauri runtime (tests, plain browser): nothing can send the event.
      .catch(() => {});
    return () => {
      unmounted = true;
      stopListening?.();
    };
  }, [showWorkspaceNotice]);
}
