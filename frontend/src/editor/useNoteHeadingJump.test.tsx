import { act, cleanup, render } from '@testing-library/react';
import { useRef, type ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { requestNoteHeadingJump, useNoteHeadingJumpStore } from '../lib/noteHeadingJump';
import { useToastStore } from '../lib/toastStore';
import type { NoteDto, NoteScreenMode } from '../types';
import { NOTE_HEADING_JUMP_CONFIG, useNoteHeadingJump } from './useNoteHeadingJump';

const READ_BODY = (
  <div className="editor-read-body">
    <h2>Trial 14</h2><p>a</p><h2>Trial 17</h2><p>b</p>
  </div>
);

function noteOfType(type: NoteDto['type'], lock: Partial<NoteDto> = {}): NoteDto {
  return { id: 'journal', type, title: 'Journal', pin_locked: false, unlocked: false, ...lock } as NoteDto;
}

function OpenNote({ noteId, bodyVisible, note = noteOfType('note'), mode = 'read', children = READ_BODY }: {
  noteId: string;
  bodyVisible: boolean;
  note?: NoteDto;
  mode?: NoteScreenMode;
  children?: ReactNode;
}) {
  const containerRef = useRef<HTMLDivElement>(null);
  useNoteHeadingJump({ noteId, note, mode, bodyVisible, editorContainerRef: containerRef });
  return <div ref={containerRef}>{children}</div>;
}

function lastToastMessage(): string | undefined {
  const toasts = useToastStore.getState().queuedToasts;
  return toasts[toasts.length - 1]?.message;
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

  it('in Edit mode, skips a heading hidden in a %%comment%% so slugs match core and Read mode', async () => {
    requestNoteHeadingJump('journal', 'trial-2');
    render(
      <OpenNote noteId="journal" bodyVisible mode="edit">
        <div className="lexical-content-editable">
          <p>%%</p><h2>Trial</h2><p>%%</p>
          <h2>Trial</h2><p>first visible</p>
          <h2 data-testid="second-visible">Trial</h2><p>second visible</p>
        </div>
      </OpenNote>,
    );
    await nextFrame();
    const scrolledHeading = vi.mocked(Element.prototype.scrollIntoView).mock.contexts[0] as HTMLElement;
    expect(scrolledHeading.dataset.testid).toBe('second-visible');
  });

  it.each([
    ['Source mode', noteOfType('note'), 'source' as const],
    ['a drawing', noteOfType('drawing'), 'edit' as const],
    ['a table', noteOfType('table'), 'read' as const],
    ['a picture', noteOfType('picture'), 'read' as const],
    ['a locked placeholder', noteOfType('note', { pin_locked: true }), 'read' as const],
  ])('says the heading cannot be shown in %s instead of failing silently', async (_surface, note, mode) => {
    requestNoteHeadingJump('journal', 'trial-17');
    render(<OpenNote noteId="journal" bodyVisible note={note} mode={mode} />);
    await nextFrame();
    expect(Element.prototype.scrollIntoView).not.toHaveBeenCalled();
    expect(lastToastMessage()).toMatch(/#trial-17\) cannot be shown here/);
    expect(useNoteHeadingJumpStore.getState().pendingJump).toBeNull();
  });

  it('gives up with a notice when the body never appears within the time limit', async () => {
    let now = 0;
    const clock = vi.spyOn(performance, 'now').mockImplementation(() => now);
    requestNoteHeadingJump('journal', 'trial-17');
    render(<OpenNote noteId="journal" bodyVisible mode="edit">{null}</OpenNote>);
    await nextFrame();
    expect(useNoteHeadingJumpStore.getState().pendingJump).not.toBeNull();
    now = NOTE_HEADING_JUMP_CONFIG.maximumNoteBodyWaitMilliseconds + 1;
    await nextFrame();
    expect(lastToastMessage()).toMatch(/cannot be shown here/);
    expect(useNoteHeadingJumpStore.getState().pendingJump).toBeNull();
    clock.mockRestore();
  });

  it('leaves a request for another note alone', async () => {
    requestNoteHeadingJump('other-note', 'trial-17');
    render(<OpenNote noteId="journal" bodyVisible />);
    await nextFrame();
    expect(Element.prototype.scrollIntoView).not.toHaveBeenCalled();
    expect(useNoteHeadingJumpStore.getState().pendingJump?.noteId).toBe('other-note');
  });
});
