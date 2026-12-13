import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ANCHORED_POPOVER_CONFIG } from '../lib/anchoredPopoverPosition';
import { fakeVisualViewport } from '../test/fakeVisualViewport';
import { OverflowMenu, type OverflowMenuEntry } from './OverflowMenu';

const GAP = ANCHORED_POPOVER_CONFIG.viewportEdgeGapPixels;
const A03S_WIDTH = 384;
const A03S_HEIGHT = 601;
const TRIGGER_SIZE = 44;
const MENU_WIDTH = 200;
const MENU_CONTENT_HEIGHT = 180;

const items: OverflowMenuEntry[] = [
  { key: 'todo', label: 'To do', onSelect: vi.fn() },
  { key: 'doing', label: 'In progress', onSelect: vi.fn() },
  { key: 'done', label: 'Done', onSelect: vi.fn() },
];

let restoreViewport: () => void;
beforeEach(() => {
  restoreViewport = fakeVisualViewport(A03S_HEIGHT).restore;
  vi.spyOn(document.documentElement, 'clientWidth', 'get').mockReturnValue(A03S_WIDTH);
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(MENU_WIDTH);
  vi.spyOn(HTMLElement.prototype, 'scrollHeight', 'get').mockReturnValue(MENU_CONTENT_HEIGHT);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  restoreViewport();
});

function openMenuWithTriggerAt(top: number, left: number) {
  render(<OverflowMenu items={items} triggerAriaLabel="Change status" menuAriaLabel="Status" />);
  const trigger = screen.getByRole('button', { name: 'Change status' });
  vi.spyOn(trigger, 'getBoundingClientRect').mockReturnValue(
    DOMRect.fromRect({ x: left, y: top, width: TRIGGER_SIZE, height: TRIGGER_SIZE }),
  );
  fireEvent.click(trigger);
  return screen.getByRole('menu', { name: 'Status' });
}

describe('OverflowMenu placement', () => {
  it('pins the menu with fixed coordinates below a trigger that has room', () => {
    const menu = openMenuWithTriggerAt(100, 300);
    expect(menu.classList.contains('overflow-menu-popover--anchored')).toBe(true);
    expect(menu.style.top).toBe(`${100 + TRIGGER_SIZE + GAP}px`);
    expect(menu.style.left).toBe(`${300 + TRIGGER_SIZE - MENU_WIDTH}px`);
  });

  it('flips above a trigger at the bottom of the viewport and stays inside it', () => {
    const triggerTop = A03S_HEIGHT - TRIGGER_SIZE - GAP;
    const menu = openMenuWithTriggerAt(triggerTop, 320);
    const top = parseFloat(menu.style.top);
    expect(top + MENU_CONTENT_HEIGHT).toBe(triggerTop - GAP);
    expect(top).toBeGreaterThanOrEqual(GAP);
    const left = parseFloat(menu.style.left);
    expect(left + MENU_WIDTH).toBeLessThanOrEqual(A03S_WIDTH - GAP);
  });

  it('re-places an open menu above the soft keyboard when it opens', () => {
    const fake = fakeVisualViewport(A03S_HEIGHT);
    const menu = openMenuWithTriggerAt(300, 300);
    expect(parseFloat(menu.style.top)).toBe(300 + TRIGGER_SIZE + GAP);
    fake.showKeyboard(280);
    expect(parseFloat(menu.style.top) + MENU_CONTENT_HEIGHT).toBe(300 - GAP);
    fake.restore();
  });
});
