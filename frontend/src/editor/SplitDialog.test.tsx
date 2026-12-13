import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SplitDialog } from './SplitDialog';
import { answerConfirmDialog, renderConfirmDialogHost } from '../components/confirmDialogTestHelpers';
import type { HeadingSplitPoint } from '../types';

afterEach(cleanup);

const utf8Length = (text: string) => new TextEncoder().encode(text).length;
const JOURNAL = 'Café notes.\n\n## Trial 14\n\nAngle 30°.\n\n## Trial 15\n\nDone.';
const JOURNAL_HEADINGS: HeadingSplitPoint[] = [
  { level: 2, text: 'Trial 14', byte_start: utf8Length('Café notes.\n\n') },
  { level: 2, text: 'Trial 15', byte_start: utf8Length('Café notes.\n\n## Trial 14\n\nAngle 30°.\n\n') },
];

function renderSplit(overrides: Partial<Parameters<typeof SplitDialog>[0]> = {}) {
  const props = {
    body: JOURNAL,
    sourceCursorIndex: null,
    loadHeadingSplitPoints: vi.fn(async () => JOURNAL_HEADINGS),
    onClose: vi.fn(),
    onSplit: vi.fn(async () => null),
    ...overrides,
  };
  render(<SplitDialog {...props} />);
  return props;
}

describe('SplitDialog', () => {
  it('offers each heading and previews the split before the chosen one', async () => {
    renderSplit();
    const second = await screen.findByRole('radio', { name: 'Before “Trial 15”' });
    // The first heading is chosen by default.
    expect((screen.getByRole('radio', { name: 'Before “Trial 14”' }) as HTMLInputElement).checked).toBe(true);

    fireEvent.click(second);

    // Testing Library collapses the preview's line breaks to single spaces.
    expect(screen.getByText('## Trial 15 Done.')).toBeTruthy();
    expect(screen.getByText('Café notes. ## Trial 14 Angle 30°.')).toBeTruthy();
  });

  it('sends the heading’s byte offset and names the second note after the heading', async () => {
    const props = renderSplit();
    fireEvent.click(await screen.findByRole('radio', { name: 'Before “Trial 15”' }));
    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    const trial15Index = JOURNAL.indexOf('## Trial 15');
    await waitFor(() => expect(props.onSplit).toHaveBeenCalledWith({
      splitAtUtf8Byte: JOURNAL_HEADINGS[1].byte_start,
      expectedTextBeforeSplit: JOURNAL.slice(0, trial15Index),
      expectedTextAfterSplit: JOURNAL.slice(trial15Index),
    }, 'Trial 15'));
    expect(props.onClose).toHaveBeenCalled();
  });

  it('keeps Split at the cursor in Source mode, as a UTF-8 byte offset', async () => {
    const body = 'café ☕ naïve tail';
    const props = renderSplit({ body, sourceCursorIndex: 'café ☕'.length, loadHeadingSplitPoints: vi.fn(async () => []) });

    expect((screen.getByRole('radio', { name: 'Split at cursor' }) as HTMLInputElement).checked).toBe(true);
    expect(screen.getByText('naïve tail')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    await waitFor(() => expect(props.onSplit).toHaveBeenCalledWith({
      splitAtUtf8Byte: utf8Length('café ☕'),
      expectedTextBeforeSplit: 'café ☕',
      expectedTextAfterSplit: ' naïve tail',
    }, undefined));
  });

  it('explains what to do when there is no heading and no cursor', async () => {
    renderSplit({ body: 'alpha beta', loadHeadingSplitPoints: vi.fn(async () => []) });

    expect(await screen.findByText(/no headings to split before/)).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Split note' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('stays open and shows the error when core refuses the split', async () => {
    const props = renderSplit({ onSplit: vi.fn(async () => 'Locked: note is PIN-locked') });
    await screen.findByRole('radio', { name: 'Before “Trial 14”' });

    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    expect((await screen.findByText(/PIN-locked/)).getAttribute('role')).toBe('alert');
    expect(props.onClose).not.toHaveBeenCalled();
  });

  it('asks before Escape drops a typed second-note title', async () => {
    renderConfirmDialogHost();
    const props = renderSplit();
    await screen.findByRole('radio', { name: 'Before “Trial 14”' });

    fireEvent.change(screen.getByLabelText('Second note title'), { target: { value: 'Beta' } });
    fireEvent.keyDown(screen.getByRole('dialog', { name: 'Split note' }), { key: 'Escape' });

    expect(await answerConfirmDialog(false)).toBe('Discard the second note title you typed?');
    expect(props.onClose).not.toHaveBeenCalled();
  });

  it('closes an untouched split dialog on Escape at once', async () => {
    const props = renderSplit();
    await screen.findByRole('radio', { name: 'Before “Trial 14”' });
    fireEvent.keyDown(screen.getByRole('dialog', { name: 'Split note' }), { key: 'Escape' });
    expect(props.onClose).toHaveBeenCalledTimes(1);
  });
});
