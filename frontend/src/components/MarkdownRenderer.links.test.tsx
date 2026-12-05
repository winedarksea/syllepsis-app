import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MarkdownRenderer } from './MarkdownRenderer';

const mocks = vi.hoisted(() => ({
  renderedHtml: '',
  openEditor: vi.fn(),
  openUrl: vi.fn(),
}));

vi.mock('../lib/api', () => ({
  api: { renderNoteMarkdown: vi.fn(async () => mocks.renderedHtml) },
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
  });

  it('opens syllepsis note links in-app', async () => {
    const { container } = await renderWithHtml('<p><a href="syllepsis://note/abc-123">x</a></p>');
    expect(clickLink(container)).toBe(false);
    expect(mocks.openEditor).toHaveBeenCalledWith('abc-123');
    expect(mocks.openUrl).not.toHaveBeenCalled();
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
});
