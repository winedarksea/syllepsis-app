import { beforeEach, describe, expect, it } from 'vitest';
import {
  consumeNoteHeadingJump, findRenderedHeadingBySlug, requestNoteHeadingJump, useNoteHeadingJumpStore,
} from './noteHeadingJump';

function renderedBody(html: string): HTMLElement {
  const container = document.createElement('div');
  container.innerHTML = html;
  return container;
}

describe('findRenderedHeadingBySlug', () => {
  const body = renderedBody(
    '<h2>Trial</h2><p>a</p><h2>Notes on the <em>Trial</em></h2><h2>Trial</h2><h3>Café résumé</h3>',
  );

  it('finds a heading by the shared slug rule, counting repeats in reading order', () => {
    expect(findRenderedHeadingBySlug(body, 'trial')?.textContent).toBe('Trial');
    expect(findRenderedHeadingBySlug(body, 'trial-2')).toBe(body.querySelectorAll('h2')[2]);
    expect(findRenderedHeadingBySlug(body, 'notes-trial')?.textContent).toBe('Notes on the Trial');
  });

  it('accepts a percent-encoded fragment', () => {
    expect(findRenderedHeadingBySlug(body, 'cafe%2Dresume')?.tagName).toBe('H3');
  });

  it('returns null for a heading that is gone or a malformed fragment', () => {
    expect(findRenderedHeadingBySlug(body, 'trial-3')).toBeNull();
    expect(findRenderedHeadingBySlug(body, '%E0%A4%A')).toBeNull();
  });
});

describe('findRenderedHeadingBySlug with comments shown as text (Edit mode)', () => {
  it('skips headings inside a %%comment%% spanning blocks, and only when asked to', () => {
    const editBody = renderedBody('<p>%%</p><h2>Trial</h2><p>%%</p><h2>Trial</h2><p>x</p><h2>Trial</h2>');
    const [hidden, firstVisible, secondVisible] = Array.from(editBody.querySelectorAll('h2'));
    expect(findRenderedHeadingBySlug(editBody, 'trial', true)).toBe(firstVisible);
    expect(findRenderedHeadingBySlug(editBody, 'trial-2', true)).toBe(secondVisible);
    expect(findRenderedHeadingBySlug(editBody, 'trial')).toBe(hidden);
  });

  it('skips a heading carrying an inline comment, as core does', () => {
    const editBody = renderedBody('<h2>Trial %%draft%%</h2><h2>Trial</h2>');
    expect(findRenderedHeadingBySlug(editBody, 'trial', true)).toBe(editBody.querySelectorAll('h2')[1]);
  });
});

describe('heading jump requests', () => {
  beforeEach(() => useNoteHeadingJumpStore.setState({ pendingJump: null }));

  it('consuming an older request leaves a newer one pending', () => {
    requestNoteHeadingJump('note-a', 'intro');
    const older = useNoteHeadingJumpStore.getState().pendingJump!;
    requestNoteHeadingJump('note-b', 'results');
    consumeNoteHeadingJump(older.token);
    expect(useNoteHeadingJumpStore.getState().pendingJump).toMatchObject({ noteId: 'note-b', headingSlug: 'results' });
  });
});
