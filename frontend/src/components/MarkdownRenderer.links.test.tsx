import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MarkdownRenderer } from './MarkdownRenderer';
import { useNoteHeadingJumpStore } from '../lib/noteHeadingJump';

const mocks = vi.hoisted(() => ({
  renderedHtml: '',
  openEditor: vi.fn(),
  openUrl: vi.fn(),
  resolveNoteLink: vi.fn<(id: string) => Promise<string | null>>(),
}));

vi.mock('../lib/api', () => ({
  api: {
    renderNoteMarkdown: vi.fn(async () => mocks.renderedHtml),
    resolveNoteLink: mocks.resolveNoteLink,
  },
}));

vi.mock('../lib/store', () => ({
  useStore: () => ({ openEditor: mocks.openEditor }),
}));

vi.mock('@tauri-apps/plugin-opener', () => ({
  openUrl: mocks.openUrl,
}));

async function renderWithHtml(html: string) {
  mocks.renderedHtml = html;
  const view = render(<MarkdownRenderer markdown="ignored" />);
  await waitFor(() => expect(view.container.firstElementChild?.innerHTML).toBe(html));
  return view;
}

/** Renders inside a clickable parent, like book view's note card that opens its note on click. */
async function renderInsideClickableParent(html: string, onParentClick: () => void) {
  mocks.renderedHtml = html;
  const view = render(
    <div onClick={onParentClick}>
      <MarkdownRenderer markdown="ignored" />
    </div>,
  );
  await waitFor(() => expect(view.container.querySelector('.rendered-probe, a, .syl-cloze')).not.toBeNull());
  return view;
}

/** For markup the sanitizer may re-serialize: wait until something has been rendered. */
async function renderSettled(html: string) {
  mocks.renderedHtml = html;
  const view = render(<MarkdownRenderer markdown="ignored" />);
  await waitFor(() => expect(view.container.querySelector('svg')).not.toBeNull());
  return view;
}

function clickLink(container: HTMLElement): boolean {
  const link = container.querySelector('a');
  if (!link) throw new Error('rendered output has no link');
  // fireEvent returns false when a handler called preventDefault.
  return fireEvent.click(link);
}

describe('MarkdownRenderer link clicks', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
    Element.prototype.scrollIntoView = vi.fn();
    mocks.resolveNoteLink.mockImplementation(async (id) => id);
  });

  it('opens syllepsis note links in-app', async () => {
    const { container } = await renderWithHtml('<p><a href="syllepsis://note/abc-123">x</a></p>');
    expect(clickLink(container)).toBe(false);
    await waitFor(() => expect(mocks.openEditor).toHaveBeenCalledWith('abc-123'));
    expect(mocks.openUrl).not.toHaveBeenCalled();
  });

  it('opens the note of a link that names a heading, without the heading slug', async () => {
    const { container } = await renderWithHtml('<p><a href="syllepsis://note/abc-123#results">x</a></p>');
    expect(clickLink(container)).toBe(false);
    await waitFor(() => expect(mocks.openEditor).toHaveBeenCalledWith('abc-123'));
    expect(mocks.resolveNoteLink).toHaveBeenCalledWith('abc-123');
  });

  it('asks the editor to land on the linked heading of the note the link resolves to', async () => {
    useNoteHeadingJumpStore.setState({ pendingJump: null });
    mocks.resolveNoteLink.mockResolvedValue('renamed-abc-123');
    const { container } = await renderWithHtml('<p><a href="syllepsis://note/abc-123#trial-17">x</a></p>');
    clickLink(container);
    await waitFor(() => expect(mocks.openEditor).toHaveBeenCalledWith('renamed-abc-123'));
    expect(useNoteHeadingJumpStore.getState().pendingJump).toMatchObject({
      noteId: 'renamed-abc-123', headingSlug: 'trial-17',
    });
  });

  it('opens the note a merged note now lives in', async () => {
    mocks.resolveNoteLink.mockResolvedValue('merged-target');
    const { container } = await renderWithHtml('<p><a href="syllepsis://note/merged-source">x</a></p>');
    expect(clickLink(container)).toBe(false);
    await waitFor(() => expect(mocks.openEditor).toHaveBeenCalledWith('merged-target'));
    expect(mocks.resolveNoteLink).toHaveBeenCalledWith('merged-source');
    expect(mocks.openEditor).toHaveBeenCalledTimes(1);
  });

  it('opens the linked id when nothing resolves, so the editor reports the missing note', async () => {
    mocks.resolveNoteLink.mockResolvedValue(null);
    const { container } = await renderWithHtml('<p><a href="syllepsis://note/gone">x</a></p>');
    clickLink(container);
    await waitFor(() => expect(mocks.openEditor).toHaveBeenCalledWith('gone'));
  });

  it('opens web links externally instead of navigating the webview', async () => {
    const { container } = await renderWithHtml('<p><a href="https://example.com/">x</a></p>');
    expect(clickLink(container)).toBe(false);
    expect(mocks.openUrl).toHaveBeenCalledWith('https://example.com/');
  });

  it('prevents relative links from unloading the app', async () => {
    const { container } = await renderWithHtml('<p><a href="other-note.md">x</a></p>');
    expect(clickLink(container)).toBe(false);
    expect(mocks.openUrl).not.toHaveBeenCalled();
    expect(mocks.openEditor).not.toHaveBeenCalled();
  });

  it('intercepts SVG anchors that carry only xlink:href so the webview does not navigate', async () => {
    const svgWithRelativeLink =
      '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">'
      + '<a xlink:href="other.md"><rect width="10" height="10"></rect></a></svg>';
    const { container } = await renderSettled(svgWithRelativeLink);
    const rect = container.querySelector('rect');
    if (!rect) throw new Error('sanitized output lost the SVG rect');
    expect(fireEvent.click(rect)).toBe(false);
    expect(mocks.openUrl).not.toHaveBeenCalled();
    expect(mocks.openEditor).not.toHaveBeenCalled();
  });

  it('opens syllepsis note links inside SVG anchors in-app', async () => {
    const svgWithNoteLink =
      '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">'
      + '<a xlink:href="syllepsis://note/drawing-target"><rect width="10" height="10"></rect></a></svg>';
    const { container } = await renderSettled(svgWithNoteLink);
    expect(fireEvent.click(container.querySelector('rect')!)).toBe(false);
    await waitFor(() => expect(mocks.openEditor).toHaveBeenCalledWith('drawing-target'));
  });

  it('does not let a note link click bubble to the containing card', async () => {
    const parentClick = vi.fn();
    const { container } = await renderInsideClickableParent(
      '<p><a href="syllepsis://note/link-target">x</a></p>', parentClick,
    );
    fireEvent.click(container.querySelector('a')!);
    await waitFor(() => expect(mocks.openEditor).toHaveBeenCalledWith('link-target'));
    expect(parentClick).not.toHaveBeenCalled();
  });

  it('does not let an external link click bubble to the containing card', async () => {
    const parentClick = vi.fn();
    const { container } = await renderInsideClickableParent(
      '<p><a href="https://example.com/">x</a></p>', parentClick,
    );
    fireEvent.click(container.querySelector('a')!);
    expect(parentClick).not.toHaveBeenCalled();
  });

  it('lets an unhandled relative link click bubble to the containing card', async () => {
    const parentClick = vi.fn();
    const { container } = await renderInsideClickableParent('<p><a href="other-note.md">x</a></p>', parentClick);
    expect(fireEvent.click(container.querySelector('a')!)).toBe(false);
    expect(parentClick).toHaveBeenCalledTimes(1);
  });

  it('lets clicks on plain text bubble to the containing card', async () => {
    const parentClick = vi.fn();
    const { container } = await renderInsideClickableParent(
      '<p class="rendered-probe">plain</p>', parentClick,
    );
    fireEvent.click(container.querySelector('.rendered-probe')!);
    expect(parentClick).toHaveBeenCalledTimes(1);
  });

  it('keeps fragment links in place and scrolls to the target heading', async () => {
    const { container } = await renderWithHtml('<p><a href="#later">x</a></p><h2 id="later">Later</h2>');
    expect(clickLink(container)).toBe(false);
    expect(container.querySelector('#later')!.scrollIntoView).toHaveBeenCalled();
  });
});

describe('MarkdownRenderer cloze toggling', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('reveals the answer on click and hides it again on a second click', async () => {
    const { container } = await renderWithHtml(
      '<p><button type="button" class="syl-cloze" data-hidden="Paris">capital</button></p>',
    );
    const cloze = container.querySelector<HTMLButtonElement>('.syl-cloze')!;

    fireEvent.click(cloze);
    expect(cloze.classList.contains('revealed')).toBe(true);
    expect(cloze.textContent).toBe('Paris');

    fireEvent.click(cloze);
    expect(cloze.classList.contains('revealed')).toBe(false);
    expect(cloze.textContent).toBe('capital');

    fireEvent.click(cloze);
    expect(cloze.textContent).toBe('Paris');
  });

  it('does not let a cloze click bubble to the containing card', async () => {
    const parentClick = vi.fn();
    const { container } = await renderInsideClickableParent(
      '<p><button type="button" class="syl-cloze" data-hidden="Paris">capital</button></p>', parentClick,
    );
    fireEvent.click(container.querySelector('.syl-cloze')!);
    expect(parentClick).not.toHaveBeenCalled();
  });
});
