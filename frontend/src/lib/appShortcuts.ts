// App-wide keyboard shortcut registry: one window keydown listener dispatches to registrations.
// `mod` is Cmd on Apple platforms and Ctrl elsewhere; the other of the two must not be held, so
// macOS text-field bindings such as Ctrl+F (forward one character) keep working.
//
// Several registrations may share a key. The newest one whose `when` accepts the event handles it,
// so a component-scoped registration (useAppShortcut, active while mounted) overrides an app-wide
// one for as long as it is mounted, and a `when` that checks the event target scopes a shortcut to
// part of the page (Cmd/Ctrl+S anywhere inside the editor).

import { useEffect, useRef } from 'react';

export type AppShortcutModifier = 'mod';

export interface AppShortcutDefinition {
  id: string;
  /** `KeyboardEvent.key`, compared case-insensitively ("n", "k"). */
  key: string;
  modifier: AppShortcutModifier;
  /** What the shortcut does, for tooltips and help ("New note"). */
  label: string;
}

export interface AppShortcutRegistration extends AppShortcutDefinition {
  handler: (event: KeyboardEvent) => void;
  /** Extra condition, checked per event; false leaves the event to older registrations. */
  when?: (event: KeyboardEvent) => boolean;
  /** Fire even while a modal dialog is open. Off by default: a dialog owns the keyboard. */
  allowWhileModalDialogOpen?: boolean;
}

/** Shortcuts known up front, so tooltips can show their keys before (or without) a registration. */
export const APP_SHORTCUTS = {
  newNote: { id: 'new-note', key: 'n', modifier: 'mod', label: 'New note' },
  openSearch: { id: 'open-search', key: 'k', modifier: 'mod', label: 'Search' },
  findInNote: { id: 'find-in-note', key: 'f', modifier: 'mod', label: 'Find in note' },
  saveNote: { id: 'save-note', key: 's', modifier: 'mod', label: 'Save' },
} as const satisfies Record<string, AppShortcutDefinition>;

const APPLE_PLATFORM_PATTERN = /Mac|iPhone|iPad|iPod/i;
const MODAL_DIALOG_SELECTOR = '[aria-modal="true"]';

const activeRegistrations: AppShortcutRegistration[] = [];
let windowListenerAttached = false;

/** Read per call (cheap), so tests can switch platforms. */
export function isApplePlatform(): boolean {
  if (typeof navigator === 'undefined') return false;
  const userAgentDataPlatform = (navigator as Navigator & { userAgentData?: { platform?: string } })
    .userAgentData?.platform;
  return APPLE_PLATFORM_PATTERN.test(userAgentDataPlatform || navigator.platform || navigator.userAgent);
}

function modifierMatches(event: KeyboardEvent, modifier: AppShortcutModifier): boolean {
  if (modifier !== 'mod' || event.altKey || event.shiftKey) return false;
  return isApplePlatform()
    ? event.metaKey && !event.ctrlKey
    : event.ctrlKey && !event.metaKey;
}

function modalDialogIsOpen(): boolean {
  return typeof document !== 'undefined' && document.querySelector(MODAL_DIALOG_SELECTOR) !== null;
}

function dispatchAppShortcut(event: KeyboardEvent) {
  // A held key repeats; a shortcut that creates a note must fire once per press.
  if (event.repeat || event.isComposing || event.defaultPrevented) return;
  const pressedKey = event.key.toLowerCase();
  const modalOpen = modalDialogIsOpen();
  for (let index = activeRegistrations.length - 1; index >= 0; index -= 1) {
    const registration = activeRegistrations[index];
    if (registration.key.toLowerCase() !== pressedKey) continue;
    if (!modifierMatches(event, registration.modifier)) continue;
    if (modalOpen && !registration.allowWhileModalDialogOpen) continue;
    if (registration.when && !registration.when(event)) continue;
    event.preventDefault();
    registration.handler(event);
    return;
  }
}

/** Registers a shortcut; returns its unregister function. */
export function registerAppShortcut(registration: AppShortcutRegistration): () => void {
  activeRegistrations.push(registration);
  if (!windowListenerAttached && typeof window !== 'undefined') {
    window.addEventListener('keydown', dispatchAppShortcut);
    windowListenerAttached = true;
  }
  return () => {
    const index = activeRegistrations.indexOf(registration);
    if (index !== -1) activeRegistrations.splice(index, 1);
    if (activeRegistrations.length === 0 && windowListenerAttached) {
      window.removeEventListener('keydown', dispatchAppShortcut);
      windowListenerAttached = false;
    }
  };
}

/** "⌘N" on Apple platforms, "Ctrl+N" elsewhere. */
export function formatShortcutKeys(definition: Pick<AppShortcutDefinition, 'key' | 'modifier'>): string {
  const keyText = definition.key.length === 1 ? definition.key.toUpperCase() : definition.key;
  return isApplePlatform() ? `⌘${keyText}` : `Ctrl+${keyText}`;
}

function findShortcutDefinition(id: string): AppShortcutDefinition | undefined {
  const known = Object.values(APP_SHORTCUTS).find((definition) => definition.id === id);
  return known ?? activeRegistrations.find((registration) => registration.id === id);
}

/** The keys for shortcut `id` ("⌘N" / "Ctrl+N"), or "" when no such shortcut exists. */
export function formatShortcutForTooltip(id: string): string {
  const definition = findShortcutDefinition(id);
  return definition ? formatShortcutKeys(definition) : '';
}

/** `label` followed by the shortcut's keys: "New note (⌘N)". */
export function labelWithShortcut(label: string, id: string): string {
  const keys = formatShortcutForTooltip(id);
  return keys ? `${label} (${keys})` : label;
}

/** Registers `registration` while the calling component is mounted (and `enabled`). The latest
 * handler and `when` are always used, so callers need not memoize them. */
export function useAppShortcut(registration: AppShortcutRegistration, enabled = true): void {
  const latestRegistration = useRef(registration);
  useEffect(() => {
    latestRegistration.current = registration;
  });
  const { id, key, modifier, label, allowWhileModalDialogOpen } = registration;
  const hasWhen = registration.when !== undefined;
  useEffect(() => {
    if (!enabled) return;
    return registerAppShortcut({
      id,
      key,
      modifier,
      label,
      allowWhileModalDialogOpen,
      handler: (event) => latestRegistration.current.handler(event),
      when: hasWhen ? (event) => latestRegistration.current.when?.(event) ?? true : undefined,
    });
  }, [enabled, id, key, modifier, label, allowWhileModalDialogOpen, hasWhen]);
}

/** Test-only: drops every registration and the window listener. */
export function resetAppShortcutsForTests(): void {
  activeRegistrations.length = 0;
  if (windowListenerAttached) window.removeEventListener('keydown', dispatchAppShortcut);
  windowListenerAttached = false;
}
