import { afterEach, describe, expect, it, vi } from 'vitest';
import { listenForOutsidePress } from './outsidePress';

let stopListening: (() => void) | null = null;

afterEach(() => {
  stopListening?.();
  stopListening = null;
  document.body.innerHTML = '';
});

function setup() {
  const inside = document.createElement('div');
  const outside = document.createElement('div');
  document.body.append(inside, outside);
  const onOutsidePress = vi.fn();
  stopListening = listenForOutsidePress((target) => !inside.contains(target), onOutsidePress);
  return { inside, outside, onOutsidePress };
}

/** jsdom has no PointerEvent: a MouseEvent carrying the pointer fields stands in for it. */
function firePointer(target: Element, type: string, pointerType: string, pointerId = 1) {
  const event = new MouseEvent(type, { bubbles: true });
  Object.assign(event, { pointerType, pointerId });
  target.dispatchEvent(event);
}

describe('listenForOutsidePress', () => {
  it('dismisses on a mouse press outside at pointerdown', () => {
    const { outside, onOutsidePress } = setup();
    firePointer(outside, 'pointerdown', 'mouse');
    expect(onOutsidePress).toHaveBeenCalledTimes(1);
  });

  it('ignores presses inside', () => {
    const { inside, onOutsidePress } = setup();
    firePointer(inside, 'pointerdown', 'mouse');
    firePointer(inside, 'pointerdown', 'touch');
    firePointer(inside, 'pointerup', 'touch');
    expect(onOutsidePress).not.toHaveBeenCalled();
  });

  it('waits for a touch to end before dismissing', () => {
    const { outside, onOutsidePress } = setup();
    firePointer(outside, 'pointerdown', 'touch');
    expect(onOutsidePress).not.toHaveBeenCalled();
    firePointer(outside, 'pointerup', 'touch');
    expect(onOutsidePress).toHaveBeenCalledTimes(1);
  });

  it('does not dismiss on a touch the system claims (Android edge Back sends pointercancel)', () => {
    const { outside, onOutsidePress } = setup();
    firePointer(outside, 'pointerdown', 'touch');
    firePointer(outside, 'pointercancel', 'touch');
    firePointer(outside, 'pointerup', 'touch');
    expect(onOutsidePress).not.toHaveBeenCalled();
  });

  it('stops listening once removed', () => {
    const { outside, onOutsidePress } = setup();
    firePointer(outside, 'pointerdown', 'touch');
    stopListening?.();
    stopListening = null;
    firePointer(outside, 'pointerup', 'touch');
    firePointer(outside, 'pointerdown', 'mouse');
    expect(onOutsidePress).not.toHaveBeenCalled();
  });
});
