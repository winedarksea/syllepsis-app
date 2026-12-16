import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { HeadingPickerDialog } from './HeadingPickerDialog';

const BODY = '## Trial 1\n\nText\n\n### Notes\n\nMore\n\n## Trial 1\n\nEnd';

afterEach(cleanup);

function renderPicker(overrides: Partial<Parameters<typeof HeadingPickerDialog>[0]> = {}) {
  const handlers = { onJump: vi.fn(), onSplit: vi.fn(), onClose: vi.fn() };
  render(<HeadingPickerDialog bodyMarkdown={BODY} jumpDisabledReason={null} splitDisabledReason={null} {...handlers} {...overrides} />);
  return handlers;
}

it('jumps to, or splits at, the heading that was tapped even when its name repeats', () => {
  const { onJump, onSplit } = renderPicker();
  fireEvent.click(screen.getAllByRole('button', { name: 'Jump to Trial 1' })[1]);
  expect(onJump.mock.calls[0][0].slug).toBe('trial-1-2');
  fireEvent.click(screen.getAllByRole('button', { name: 'Split before Trial 1' })[1]);
  expect(onSplit).toHaveBeenCalledWith({ headingIndex: 2, outlinedBody: BODY });
});

it('says why splitting or jumping is not possible, and what to do without headings', () => {
  renderPicker({ splitDisabledReason: 'Locked notes cannot be split' });
  expect(screen.getByText('Locked notes cannot be split')).toBeTruthy();
  expect(screen.getAllByRole<HTMLButtonElement>('button', { name: /^Split before/ }).every((button) => button.disabled)).toBe(true);
  cleanup();
  renderPicker({ bodyMarkdown: 'Plain text' });
  expect(screen.getByText(/No headings yet/)).toBeTruthy();
});
