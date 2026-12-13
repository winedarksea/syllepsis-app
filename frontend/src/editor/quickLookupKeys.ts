// The note lookup's insert chord, Cmd+Enter on Apple platforms and Ctrl+Enter elsewhere, the
// same modifier rule as the app shortcuts (lib/appShortcuts).

import type { KeyboardEvent } from 'react';
import { isApplePlatform } from '../lib/appShortcuts';

/** "⌘Enter" on Apple platforms, "Ctrl+Enter" elsewhere. */
export function insertLinkKeysLabel(): string {
  return isApplePlatform() ? '⌘Enter' : 'Ctrl+Enter';
}

/** The platform's insert chord: Cmd+Enter on Apple platforms, Ctrl+Enter elsewhere. */
export function isInsertLinkChord(event: Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>): boolean {
  if (event.key !== 'Enter' || event.altKey || event.shiftKey) return false;
  return isApplePlatform() ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
}
