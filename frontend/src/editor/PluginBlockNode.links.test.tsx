import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { PluginBlock } from './nodes/PluginBlockNode';

const mocks = vi.hoisted(() => ({ pluginHtml: '', openUrl: vi.fn() }));

vi.mock('../lib/api', () => ({
  api: { runRenderPlugin: vi.fn(async () => mocks.pluginHtml) },
}));

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: mocks.openUrl }));

async function renderPluginOutput(html: string) {
  mocks.pluginHtml = html;
  const view = render(<PluginBlock language="demo" code="source" />);
  await waitFor(() => expect(view.container.querySelector('div.plugin-block a')).not.toBeNull());
  return view;
}

describe('PluginBlock link clicks', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('strips syllepsis links from plugin output', async () => {
    const { container } = await renderPluginOutput('<a href="syllepsis://note/X">see</a>');
    expect(container.querySelector('a')!.getAttribute('href')).toBeNull();
  });

  it('prevents relative links in plugin output from unloading the editor', async () => {
    const { container } = await renderPluginOutput('<a href="other.md">see</a>');
    expect(fireEvent.click(container.querySelector('a')!)).toBe(false);
    expect(mocks.openUrl).not.toHaveBeenCalled();
  });

  it('opens web links from plugin output externally', async () => {
    const { container } = await renderPluginOutput('<a href="https://example.com/">see</a>');
    expect(fireEvent.click(container.querySelector('a')!)).toBe(false);
    expect(mocks.openUrl).toHaveBeenCalledWith('https://example.com/');
  });
});
