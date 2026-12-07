// The fixed books folder on platforms without a folder picker (Android, iOS), from the backend's
// platform_books_folder. null on desktop, where the user picks a folder; undefined while loading.

import { useEffect, useState } from 'react';
import { api } from './api';

let cachedPlatformBooksFolder: Promise<string | null> | null = null;

/** Fetched once per app run: the answer depends only on the platform. */
function loadPlatformBooksFolder(): Promise<string | null> {
  cachedPlatformBooksFolder ??= api.platformBooksFolder().catch((error) => {
    cachedPlatformBooksFolder = null;
    throw error;
  });
  return cachedPlatformBooksFolder;
}

/** Test seam: forget the cached answer. */
export function resetPlatformBooksFolderCache(): void {
  cachedPlatformBooksFolder = null;
}

export function usePlatformBooksFolder(onError?: (message: string) => void): string | null | undefined {
  const [folder, setFolder] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    let disposed = false;
    loadPlatformBooksFolder()
      .then((next) => { if (!disposed) setFolder(next); })
      .catch((error) => { if (!disposed) onError?.(String(error)); });
    return () => { disposed = true; };
  }, [onError]);
  return folder;
}
