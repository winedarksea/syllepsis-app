import { act, renderHook, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { GitExclusionRefreshFailed } from '../types';

type EventHandler = (event: { payload: GitExclusionRefreshFailed }) => void;
const listeners = vi.hoisted(() => new Map<string, (event: unknown) => void>());

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: unknown) => void) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  }),
}));

import { useWorkspaceNoticeStore } from '../workspaceNoticeStore';
import {
  GIT_EXCLUSION_REFRESH_FAILED_EVENT,
  useGitExclusionRefreshFailed,
} from './useGitExclusionRefreshFailed';

describe('useGitExclusionRefreshFailed', () => {
  afterEach(() => {
    listeners.clear();
    useWorkspaceNoticeStore.setState({ notice: null });
  });

  it('shows the failure as a workspace notice for its book', async () => {
    renderHook(() => useGitExclusionRefreshFailed());
    await waitFor(() => expect(listeners.has(GIT_EXCLUSION_REFRESH_FAILED_EVENT)).toBe(true));

    const handler = listeners.get(GIT_EXCLUSION_REFRESH_FAILED_EVENT) as EventHandler;
    act(() => handler({
      payload: { book_root: '/books/open', message: 'sync finished, but updating the git exclusion failed: x' },
    }));

    expect(useWorkspaceNoticeStore.getState().notice).toEqual({
      bookPath: '/books/open',
      message: 'sync finished, but updating the git exclusion failed: x',
    });
  });

  it('stops listening on unmount', async () => {
    const { unmount } = renderHook(() => useGitExclusionRefreshFailed());
    await waitFor(() => expect(listeners.has(GIT_EXCLUSION_REFRESH_FAILED_EVENT)).toBe(true));
    unmount();
    expect(listeners.has(GIT_EXCLUSION_REFRESH_FAILED_EVENT)).toBe(false);
  });
});
