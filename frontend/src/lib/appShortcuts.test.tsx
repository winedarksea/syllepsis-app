import { cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  APP_SHORTCUTS, formatShortcutForTooltip, labelWithShortcut, registerAppShortcut,
  resetAppShortcutsForTests, useAppShortcut,
} from './appShortcuts';

function setPlatform(platform: string) {
  vi.spyOn(navigator, 'platform', 'get').mockReturnValue(platform);
}

function press(key: string, init: KeyboardEventInit = {}) {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init });
  window.dispatchEvent(event);
  return event;
}

afterEach(() => {
  cleanup();
  resetAppShortcutsForTests();
  vi.restoreAllMocks();
  document.body.innerHTML = '';
});

describe('app shortcut registry', () => {
  it('maps mod to Cmd on macOS and to Ctrl elsewhere', () => {
    const handler = vi.fn();
    registerAppShortcut({ ...APP_SHORTCUTS.newNote, handler });

    setPlatform('MacIntel');
    expect(press('n', { ctrlKey: true }).defaultPrevented).toBe(false);
    expect(press('n', { metaKey: true }).defaultPrevented).toBe(true);
    expect(handler).toHaveBeenCalledTimes(1);

    setPlatform('Win32');
    press('n', { metaKey: true });
    press('N', { ctrlKey: true });
    expect(handler).toHaveBeenCalledTimes(2);
    // Extra modifiers are a different shortcut.
    press('n', { ctrlKey: true, shiftKey: true });
    press('n', { ctrlKey: true, altKey: true });
    expect(handler).toHaveBeenCalledTimes(2);
  });

  it('ignores key repeat and stops firing once unregistered', () => {
    setPlatform('Linux x86_64');
    const handler = vi.fn();
    const unregister = registerAppShortcut({ ...APP_SHORTCUTS.newNote, handler });
    press('n', { ctrlKey: true, repeat: true });
    expect(handler).not.toHaveBeenCalled();
    press('n', { ctrlKey: true });
    expect(handler).toHaveBeenCalledTimes(1);
    unregister();
    press('n', { ctrlKey: true });
    expect(handler).toHaveBeenCalledTimes(1);
  });

  it('does not fire while a modal dialog is open unless the registration allows it', () => {
    setPlatform('Win32');
    const blocked = vi.fn();
    registerAppShortcut({ ...APP_SHORTCUTS.openSearch, handler: blocked });
    const modal = document.createElement('div');
    modal.setAttribute('aria-modal', 'true');
    document.body.append(modal);
    press('k', { ctrlKey: true });
    expect(blocked).not.toHaveBeenCalled();

    const allowed = vi.fn();
    registerAppShortcut({ ...APP_SHORTCUTS.saveNote, handler: allowed, allowWhileModalDialogOpen: true });
    press('s', { ctrlKey: true });
    expect(allowed).toHaveBeenCalledTimes(1);
  });

  it('gives the newest registration whose `when` accepts the event the key', () => {
    setPlatform('Win32');
    const appWide = vi.fn();
    const scoped = vi.fn();
    registerAppShortcut({ ...APP_SHORTCUTS.saveNote, handler: appWide });
    let insideEditor = true;
    registerAppShortcut({ ...APP_SHORTCUTS.saveNote, handler: scoped, when: () => insideEditor });
    press('s', { ctrlKey: true });
    insideEditor = false;
    press('s', { ctrlKey: true });
    expect(scoped).toHaveBeenCalledTimes(1);
    expect(appWide).toHaveBeenCalledTimes(1);
  });

  it('useAppShortcut is active only while the component is mounted and uses the latest handler', () => {
    setPlatform('Win32');
    const firstHandler = vi.fn();
    const latestHandler = vi.fn();
    function Scoped({ handler }: { handler: () => void }) {
      useAppShortcut({ ...APP_SHORTCUTS.findInNote, handler });
      return null;
    }
    const { rerender, unmount } = render(<Scoped handler={firstHandler} />);
    rerender(<Scoped handler={latestHandler} />);
    press('f', { ctrlKey: true });
    expect(firstHandler).not.toHaveBeenCalled();
    expect(latestHandler).toHaveBeenCalledTimes(1);
    unmount();
    press('f', { ctrlKey: true });
    expect(latestHandler).toHaveBeenCalledTimes(1);
  });

  it('formats keys for tooltips per platform', () => {
    setPlatform('MacIntel');
    expect(formatShortcutForTooltip(APP_SHORTCUTS.newNote.id)).toBe('⌘N');
    expect(labelWithShortcut('New note', APP_SHORTCUTS.newNote.id)).toBe('New note (⌘N)');
    setPlatform('Win32');
    expect(formatShortcutForTooltip(APP_SHORTCUTS.openSearch.id)).toBe('Ctrl+K');
    expect(formatShortcutForTooltip('no-such-shortcut')).toBe('');
    expect(labelWithShortcut('Thing', 'no-such-shortcut')).toBe('Thing');
  });
  it('useAppShortcut registers nothing while disabled', () => {
    setPlatform('Win32');
    const handler = vi.fn();
    function Disabled() {
      useAppShortcut({ ...APP_SHORTCUTS.newNote, handler }, false);
      return null;
    }
    render(<Disabled />);
    press('n', { ctrlKey: true });
    expect(handler).not.toHaveBeenCalled();
    expect(formatShortcutForTooltip(APP_SHORTCUTS.newNote.id)).toBe('Ctrl+N');
  });

  it('attaches one window listener and removes it when the last registration goes', () => {
    const addListener = vi.spyOn(window, 'addEventListener');
    const removeListener = vi.spyOn(window, 'removeEventListener');
    const keydownCalls = (spy: typeof addListener) => spy.mock.calls.filter(([type]) => type === 'keydown').length;

    const unregisterFirst = registerAppShortcut({ ...APP_SHORTCUTS.newNote, handler: vi.fn() });
    const unregisterSecond = registerAppShortcut({ ...APP_SHORTCUTS.openSearch, handler: vi.fn() });
    expect(keydownCalls(addListener)).toBe(1);
    unregisterFirst();
    expect(keydownCalls(removeListener)).toBe(0);
    unregisterSecond();
    expect(keydownCalls(removeListener)).toBe(1);
  });
});
