import { act, cleanup, render, renderHook, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { Dialog } from '../components/Dialog';
import { dispatchBackPress, hasBackLayers, pushBackLayer, resetBackLayersForTests, useBackLayer } from './backLayers';
import { useNoteboxSelection } from '../views/notebox/useNoteboxSelection';
import type { NoteDto } from '../types';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));

const flushMicrotasks = () => act(async () => { await Promise.resolve(); await Promise.resolve(); });

afterEach(() => {
  cleanup();
  resetBackLayersForTests();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('back layer order', () => {
  it('sends one press to the newest overlay only, then the page, then the view history', () => {
    const calls: string[] = [];
    const removeHistory = pushBackLayer('viewHistory', () => calls.push('history'));
    const removeOverlay = pushBackLayer('overlay', () => calls.push('drawer'));
    // A page that (re)mounts after an overlay opened still sits beneath it.
    const removePage = pushBackLayer('page', () => calls.push('note'));
    const removePeek = pushBackLayer('overlay', () => calls.push('peek'));

    dispatchBackPress();
    expect(calls).toEqual(['peek']);
    removePeek();
    dispatchBackPress();
    removeOverlay();
    dispatchBackPress();
    removePage();
    dispatchBackPress();
    removeHistory();
    expect(calls).toEqual(['peek', 'drawer', 'note', 'history']);
    expect(dispatchBackPress()).toBe(false);
  });

  it('calls the latest onBack without moving the layer when the callback changes', () => {
    const first = vi.fn();
    const second = vi.fn();
    const { rerender } = renderHook(({ onBack }) => useBackLayer(true, onBack), { initialProps: { onBack: first } });
    rerender({ onBack: second });
    dispatchBackPress();
    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledTimes(1);
  });
});

describe('native back-button listener', () => {
  beforeEach(() => {
    vi.mocked(onBackButtonPress).mockReset();
    vi.stubGlobal('isTauri', true);
    vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Linux; Android 13) wv');
  });

  it('exists only while a layer can consume Back, so Back at the root leaves the app', async () => {
    const unregister = vi.fn(async () => {});
    vi.mocked(onBackButtonPress).mockResolvedValue({ plugin: 'app', event: 'back-button', channelId: 7, unregister });
    const onBack = vi.fn();
    const removeLayer = pushBackLayer('overlay', onBack);
    const removeSecondLayer = pushBackLayer('page', vi.fn());
    await flushMicrotasks();
    // One root subscription however many layers: Back is never broadcast.
    expect(onBackButtonPress).toHaveBeenCalledTimes(1);
    vi.mocked(onBackButtonPress).mock.calls[0][0]({ canGoBack: false });
    expect(onBack).toHaveBeenCalledTimes(1);

    removeLayer();
    expect(unregister).not.toHaveBeenCalled();
    removeSecondLayer();
    expect(unregister).toHaveBeenCalledTimes(1);
    expect(hasBackLayers()).toBe(false);
  });

  it('unregisters a listener whose registration settles after the last layer left', async () => {
    const unregister = vi.fn(async () => {});
    vi.mocked(onBackButtonPress).mockResolvedValue({ plugin: 'app', event: 'back-button', channelId: 8, unregister });
    pushBackLayer('overlay', vi.fn())();
    await flushMicrotasks();
    expect(unregister).toHaveBeenCalledTimes(1);
  });

  it('does not retry a failed registration in a loop', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    vi.mocked(onBackButtonPress).mockRejectedValue(new Error('no app plugin'));
    pushBackLayer('overlay', vi.fn());
    await flushMicrotasks();
    await flushMicrotasks();
    expect(onBackButtonPress).toHaveBeenCalledTimes(1);
  });
});

describe('layers from shared components', () => {
  it('closes a dialog through its Cancel path, and a busy dialog holds the press', () => {
    const onClose = vi.fn();
    const pageBack = vi.fn();
    renderHook(() => useBackLayer(true, pageBack, 'page'));
    const { rerender } = render(<Dialog open onClose={onClose} title="Place in book" dismissible={false} />);
    dispatchBackPress();
    expect(onClose).not.toHaveBeenCalled();
    expect(pageBack).not.toHaveBeenCalled();
    rerender(<Dialog open onClose={onClose} title="Place in book" />);
    dispatchBackPress();
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(pageBack).not.toHaveBeenCalled();
    rerender(<Dialog open={false} onClose={onClose} title="Place in book" />);
    expect(screen.queryByRole('dialog')).toBeNull();
    dispatchBackPress();
    expect(pageBack).toHaveBeenCalledTimes(1);
  });

  it('clears Notebox selection mode on Back', () => {
    const notes = [{ id: 'a' }, { id: 'b' }] as NoteDto[];
    const { result } = renderHook(() => useNoteboxSelection(notes));
    act(() => result.current.startSelecting('a'));
    expect(result.current.selectedNotes).toHaveLength(1);
    act(() => { dispatchBackPress(); });
    expect(result.current.selecting).toBe(false);
    expect(result.current.selectedNotes).toHaveLength(0);
    expect(hasBackLayers()).toBe(false);
  });
});
