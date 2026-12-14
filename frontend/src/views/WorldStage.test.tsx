import { cleanup, fireEvent, render, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Overlay, Pin } from '../types';
import { WorldStage } from './WorldStage';

// The stage box renders at 1200 × 620 px, so one screen pixel is one stage unit at 1× and a
// plane point (x, y) sits at (1200x, 620y) px.
const STAGE_RECT = {
  x: 0, y: 0, left: 0, top: 0, right: 1200, bottom: 620, width: 1200, height: 620, toJSON: () => ({}),
} as DOMRect;

const originalGetBoundingClientRect = HTMLElement.prototype.getBoundingClientRect;

beforeEach(() => {
  HTMLElement.prototype.getBoundingClientRect = function getBoundingClientRect(this: HTMLElement) {
    return this.classList.contains('wv-stage') ? STAGE_RECT : originalGetBoundingClientRect.call(this);
  };
});

afterEach(() => {
  HTMLElement.prototype.getBoundingClientRect = originalGetBoundingClientRect;
  cleanup();
});

function notePin(id: string, title: string, x: number, y: number): Pin {
  return { target: { kind: 'note', id, title }, point: { kind: 'plane', x, y } };
}

function imageOverlay(pins: Pin[] = [notePin('note-1', 'Note one', 0.5, 0.5)]): Overlay {
  return {
    world: { id: 'world-1', display_name: 'Test world', kind: 'image', intrinsic_dimensions: [1200, 620] },
    pins,
    regions: [{
      category: 'region-category',
      anchor: { kind: 'plane', x: 0.3, y: 0.25 },
      region: { shape: 'bounding_box', x: 0.25, y: 0.2, width: 0.2, height: 0.2 },
    }],
  };
}

function renderStage(overlay: Overlay = imageOverlay()) {
  const onOpenNote = vi.fn();
  const onOpenCategory = vi.fn();
  const view = render(
    <WorldStage
      overlay={overlay}
      backdrop={null}
      showGrid={false}
      onOpenNote={onOpenNote}
      onOpenCategory={onOpenCategory}
    />,
  );
  const stage = view.container.querySelector('.wv-stage') as HTMLElement;
  const tap = (pointerId: number, clientX: number, clientY: number) => {
    fireEvent.pointerDown(stage, { pointerId, clientX, clientY });
    fireEvent.pointerUp(stage, { pointerId, clientX, clientY });
  };
  const zoomLabel = () => view.container.querySelector('.wv-zoom-level')!.textContent;
  const pinList = () => within(view.container.querySelector('.wv-pin-list') as HTMLElement);
  return { ...view, stage, tap, zoomLabel, pinList, onOpenNote, onOpenCategory };
}

describe('world stage activation', () => {
  it('opens a tapped pin and a tapped region, but not at the end of a drag', () => {
    const { stage, tap, onOpenNote, onOpenCategory } = renderStage();

    tap(1, 600, 310);
    expect(onOpenNote).toHaveBeenCalledWith('note-1');

    tap(2, 360, 180);
    expect(onOpenCategory).toHaveBeenCalledWith('region-category');

    fireEvent.pointerDown(stage, { pointerId: 3, clientX: 600, clientY: 310 });
    fireEvent.pointerMove(stage, { pointerId: 3, clientX: 640, clientY: 310 });
    fireEvent.pointerUp(stage, { pointerId: 3, clientX: 640, clientY: 310 });
    expect(onOpenNote).toHaveBeenCalledTimes(1);
  });

  it('opens a pin from anywhere in its 44 px touch target', () => {
    const { tap, onOpenNote } = renderStage();

    tap(1, 618, 320);

    expect(onOpenNote).toHaveBeenCalledWith('note-1');
  });

  it('ignores right clicks: no note opens and no temporary pin drops', () => {
    const { stage, onOpenNote, queryByRole } = renderStage();

    for (const [pointerId, clientX, clientY] of [[1, 600, 310], [2, 1000, 500]]) {
      fireEvent.pointerDown(stage, { pointerId, clientX, clientY, pointerType: 'mouse', button: 2 });
      fireEvent.pointerUp(stage, { pointerId, clientX, clientY, pointerType: 'mouse', button: 2 });
    }

    expect(onOpenNote).not.toHaveBeenCalled();
    expect(queryByRole('dialog', { name: 'Map location' })).toBeNull();
  });

  it('moves focus to the filtered list when a group is opened from the keyboard', () => {
    const { stage, pinList } = renderStage(imageOverlay([
      notePin('a', 'Alpha', 0.5, 0.5),
      notePin('b', 'Bravo', 0.51, 0.5),
    ]));

    fireEvent.click(within(stage).getByRole('button', { name: 'Choose from 2 pins' }), { detail: 0 });

    expect(document.activeElement).toBe(pinList().getByRole('heading'));
    expect(document.activeElement?.textContent).toBe('Pins here 2');
  });

  it('opens a pin from the keyboard', () => {
    const { stage, onOpenNote } = renderStage();

    fireEvent.click(within(stage).getByRole('button', { name: 'Note one' }), { detail: 0 });

    expect(onOpenNote).toHaveBeenCalledWith('note-1');
  });
});

describe('world stage pin groups', () => {
  it('groups coincident pins and lists both titles without zooming', () => {
    const overlay = imageOverlay([
      notePin('denver', 'Denver field notes', 0.5, 0.5),
      notePin('union', 'Union Station sketches', 0.5, 0.5),
      notePin('far', 'Far away', 0.9, 0.9),
    ]);
    const { getByRole, tap, zoomLabel, pinList, onOpenNote } = renderStage(overlay);

    expect(getByRole('button', { name: 'Choose from 2 pins' })).toBeTruthy();
    tap(1, 600, 310);

    expect(onOpenNote).not.toHaveBeenCalled();
    expect(zoomLabel()).toBe('1×');
    expect(pinList().getByRole('heading').textContent).toBe('Pins here 2');
    expect(pinList().getAllByRole('button', { name: /notes|sketches/ })).toHaveLength(2);

    fireEvent.click(pinList().getByRole('button', { name: 'Union Station sketches' }));
    expect(onOpenNote).toHaveBeenCalledWith('union');

    fireEvent.click(pinList().getByRole('button', { name: 'All pins' }));
    expect(pinList().getByRole('heading').textContent).toBe('Pins 4');
  });

  it('frames a group of nearby pins, and Reset view restores the map and the list', () => {
    const overlay = imageOverlay([
      notePin('a', 'Alpha', 0.5, 0.5),
      notePin('b', 'Bravo', 0.51, 0.5),
    ]);
    const { stage, getByRole, queryByRole, tap, zoomLabel, pinList } = renderStage(overlay);

    tap(1, 606, 310);

    expect(zoomLabel()).toBe('12×');
    // 12 px apart at 1× is 144 px at 12×: two separate markers now.
    expect(within(stage).getByRole('button', { name: 'Alpha' })).toBeTruthy();
    expect(within(stage).getByRole('button', { name: 'Bravo' })).toBeTruthy();
    expect(pinList().getByRole('heading').textContent).toBe('Pins here 2');

    fireEvent.click(getByRole('button', { name: /Reset view/ }));
    expect(zoomLabel()).toBe('1×');
    expect(pinList().getByRole('heading').textContent).toBe('Pins 3');
    expect(queryByRole('button', { name: /Reset view/ })).toBeNull();
  });

  it('lists region categories with the pins and opens them', () => {
    const { pinList, onOpenCategory } = renderStage();

    fireEvent.click(pinList().getByRole('button', { name: 'region-category' }));

    expect(onOpenCategory).toHaveBeenCalledWith('region-category');
  });
});

describe('world stage camera', () => {
  it('pinches around the finger midpoint, then pans with the finger that stays', () => {
    const { stage, zoomLabel, onOpenNote, queryByRole } = renderStage();

    fireEvent.pointerDown(stage, { pointerId: 1, clientX: 500, clientY: 310 });
    fireEvent.pointerDown(stage, { pointerId: 2, clientX: 700, clientY: 310 });
    fireEvent.pointerMove(stage, { pointerId: 1, clientX: 400, clientY: 310 });
    fireEvent.pointerMove(stage, { pointerId: 2, clientX: 800, clientY: 310 });
    expect(zoomLabel()).toBe('2×');
    // Zoomed around the midpoint, the pin under it stays at (600, 310).
    expect(stage.querySelector<HTMLElement>('.wv-pin-mark')!.style.left).toBe('600px');

    fireEvent.pointerUp(stage, { pointerId: 2, clientX: 800, clientY: 310 });
    fireEvent.pointerMove(stage, { pointerId: 1, clientX: 300, clientY: 310 });
    expect(stage.querySelector<HTMLElement>('.wv-pin-mark')!.style.left).toBe('500px');
    fireEvent.pointerUp(stage, { pointerId: 1, clientX: 300, clientY: 310 });

    expect(zoomLabel()).toBe('2×');
    expect(onOpenNote).not.toHaveBeenCalled();
    expect(queryByRole('dialog', { name: 'Map location' })).toBeNull();
  });

  it('steps zoom with the − and + buttons within 1–12×', () => {
    const { getByRole, zoomLabel } = renderStage();
    const zoomOut = getByRole('button', { name: 'Zoom out' }) as HTMLButtonElement;
    const zoomIn = getByRole('button', { name: 'Zoom in' }) as HTMLButtonElement;

    expect(zoomOut.disabled).toBe(true);
    fireEvent.click(zoomIn);
    expect(zoomLabel()).toBe('2×');
    for (let step = 0; step < 4; step += 1) fireEvent.click(zoomIn);
    expect(zoomLabel()).toBe('12×');
    expect(zoomIn.disabled).toBe(true);
    fireEvent.click(zoomOut);
    expect(zoomLabel()).toBe('6×');
  });

  it('zooms on the wheel', () => {
    const { stage, zoomLabel } = renderStage();

    fireEvent.wheel(stage, { deltaY: -462, clientX: 600, clientY: 310 });

    expect(zoomLabel()).toBe('2×');
  });
});

describe('world map temporary pin', () => {
  it('shows the token popover on an empty-space tap and closes it on Escape', () => {
    const { tap, queryByRole, getByRole, getByTestId } = renderStage();

    tap(1, 1000, 500);

    expect(getByRole('dialog', { name: 'Map location' }).textContent).toContain('world-1/0.8333,0.8065');
    expect(getByTestId('world-temp-pin')).toBeTruthy();
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(queryByRole('dialog', { name: 'Map location' })).toBeNull();
  });

  it('opens the pin rather than dropping a temporary pin when a pin is tapped', () => {
    const { tap, queryByRole, queryByTestId, onOpenNote } = renderStage();

    tap(1, 600, 310);

    expect(onOpenNote).toHaveBeenCalledWith('note-1');
    expect(queryByRole('dialog', { name: 'Map location' })).toBeNull();
    expect(queryByTestId('world-temp-pin')).toBeNull();
  });

  it('does not drop a pin when the tap becomes a drag', () => {
    const { stage, queryByRole } = renderStage();

    fireEvent.pointerDown(stage, { pointerId: 1, clientX: 1000, clientY: 500 });
    fireEvent.pointerMove(stage, { pointerId: 1, clientX: 1060, clientY: 500 });
    fireEvent.pointerUp(stage, { pointerId: 1, clientX: 1060, clientY: 500 });

    expect(queryByRole('dialog', { name: 'Map location' })).toBeNull();
  });

  it('stays open when the tap jitters within the tap slop', () => {
    const { stage, getByRole } = renderStage();

    fireEvent.pointerDown(stage, { pointerId: 1, clientX: 1000, clientY: 500 });
    fireEvent.pointerMove(stage, { pointerId: 1, clientX: 1002, clientY: 501 });
    fireEvent.pointerUp(stage, { pointerId: 1, clientX: 1002, clientY: 501 });

    expect(getByRole('dialog', { name: 'Map location' })).toBeTruthy();
  });

  it('closes when the camera moves', () => {
    const { tap, getByRole, queryByRole } = renderStage();

    tap(1, 1000, 500);
    expect(getByRole('dialog', { name: 'Map location' })).toBeTruthy();
    fireEvent.click(getByRole('button', { name: 'Zoom in' }));

    expect(queryByRole('dialog', { name: 'Map location' })).toBeNull();
  });

  it('closes on an outside click and drops no pin off the edge of the earth map', () => {
    const earthOverlay: Overlay = {
      world: { id: 'earth', display_name: 'Earth', kind: 'geo' },
      pins: [],
      regions: [],
    };
    const { tap, queryByRole, getByRole } = renderStage(earthOverlay);

    tap(1, 600, 310);
    expect(getByRole('dialog', { name: 'Map location' }).textContent).toContain('earth/');
    fireEvent.pointerDown(document.body, { pointerId: 2, clientX: 0, clientY: 0 });
    expect(queryByRole('dialog', { name: 'Map location' })).toBeNull();

    // The Equal Earth outline is rounded, so the stage's top-left corner lies off the map.
    tap(3, 2, 2);
    expect(queryByRole('dialog', { name: 'Map location' })).toBeNull();
  });
});
