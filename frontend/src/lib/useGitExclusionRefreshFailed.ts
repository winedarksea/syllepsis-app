// Listens for the backend's `git-exclusion-refresh-failed` event: an operation whose writes had
// already committed (import, create, sync pass) could not update the managed `.gitignore` block,
// so a terminal commit might pick up a private note. The operation itself succeeded, so this is
// shown as a workspace notice rather than an error on that operation.

import { useBackendEvent } from './useBackendEvent';
import { useWorkspaceNoticeStore } from '../workspaceNoticeStore';
import type { GitExclusionRefreshFailed } from '../types';

/** Mirrors syllepsis_tauri::commands::publish::GIT_EXCLUSION_REFRESH_FAILED_EVENT. */
export const GIT_EXCLUSION_REFRESH_FAILED_EVENT = 'git-exclusion-refresh-failed';

/** Shows each refresh failure as a notice for the book it happened in (the banner only shows a
 * notice in its own book's workspace), so every book's events are heard, not just the open one. */
export function useGitExclusionRefreshFailed() {
  const showWorkspaceNotice = useWorkspaceNoticeStore((s) => s.showWorkspaceNotice);
  useBackendEvent<GitExclusionRefreshFailed>(GIT_EXCLUSION_REFRESH_FAILED_EVENT, (payload) => {
    showWorkspaceNotice(payload.book_root, payload.message);
  });
}
