import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { WorldPinPopover } from './WorldPinPopover';
import { dispatchBackPress, hasBackLayers, resetBackLayersForTests } from '../lib/backLayers';

afterEach(() => {
  cleanup();
  resetBackLayersForTests();
});

const pinAnchor = { clientX: 10, clientY: 20 };

describe('WorldPinPopover', () => {
  it('Android Back closes it like Escape', () => {
    const onClose = vi.fn();
    const { unmount } = render(<WorldPinPopover token="loc:1,2" anchor={pinAnchor} onClose={onClose} />);
    expect(hasBackLayers()).toBe(true);
    act(() => { dispatchBackPress(); });
    expect(onClose).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(2);
    unmount();
    expect(hasBackLayers()).toBe(false);
  });
});
