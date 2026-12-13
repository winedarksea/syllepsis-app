import { act, cleanup, render } from '@testing-library/react';
import { useRef } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { requestNoteHeadingJump, useNoteHeadingJumpStore } from '../lib/noteHeadingJump';
import { useToastStore } from '../lib/toastStore';
import { useNoteHeadingJump } from './useNoteHeadingJump';

function OpenNote({ noteId, bodyVisible }: { noteId: string; bodyVisible: boolean }) {
  const containerRef = useRef<HTMLDivElement>(null);
  useNoteHeadingJump(noteId, bodyVisible, containerRef);
  return (
    <div ref={containerRef}>
      <div className="editor-read-body">
        <h2>Trial 14</h2><p>a</p><h2>Trial 17</h2><p>b</p>
      </div>
    </div>
  );
}

async function nextFrame() {
  await act(async () => { await new Promise((resolve) => requestAnimationFrame(() => resolve(null))); });
}

describe('useNoteHeadingJump', () => {
  beforeEach(() => {
    Element.prototype.scrollIntoView = vi.fn();
    useNoteHeadingJumpStore.setState({ pendingJump: null });
    useToastStore.setState({ queuedToasts: [] });
  });
  afterEach(() => cleanup());

  it('scrolls to the linked heading once the body is visible, then forgets the request', async () => {
    requestNoteHeadingJump('journal', 'trial-17');
    const view = render(<OpenNote noteId="journal" bodyVisible={false} />);
    await nextFrame();
    expect(Element.prototype.scrollIntoView).not.toHaveBeenCalled();
    view.rerender(<OpenNote noteId="journal" bodyVisible />);
    await nextFrame();
    const scrolledHeading = vi.mocked(Element.prototype.scrollIntoView).mock.contexts[0] as HTMLElement;
    expect(scrolledHeading.textContent).toBe('Trial 17');
    expect(useNoteHeadingJumpStore.getState().pendingJump).toBeNull();
  });

  it('opens at the top and says so when the heading is gone', async () => {
    requestNoteHeadingJump('journal', 'trial-99');
    render(<OpenNote noteId="journal" bodyVisible />);
    await nextFrame();
    expect(Element.prototype.scrollIntoView).not.toHaveBeenCalled();
    expect(useToastStore.getState().queuedToasts[0]?.message).toMatch(/no longer has the heading .*#trial-99/);
  });

  it('leaves a request for another note alone', async () => {
    requestNoteHeadingJump('other-note', 'trial-17');
    render(<OpenNote noteId="journal" bodyVisible />);
    await nextFrame();
    expect(Element.prototype.scrollIntoView).not.toHaveBeenCalled();
    expect(useNoteHeadingJumpStore.getState().pendingJump?.noteId).toBe('other-note');
  });
});
