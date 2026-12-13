import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ExtractSelectionDialog, type ExtractSelection } from './ExtractSelectionDialog';

afterEach(cleanup);

const utf8Length = (text: string) => new TextEncoder().encode(text).length;
const JOURNAL = 'Café notes.\n\n## Trial 14\n\nAngle 30°.\n\n## Trial 15\n\nAngle 30°.';

function renderExtract(
  selection: ExtractSelection,
  onExtract = vi.fn(async (): Promise<string | null> => null),
  sourceTitle = 'Journal',
) {
  const onClose = vi.fn();
  render(<ExtractSelectionDialog body={JOURNAL} selection={selection} sourceTitle={sourceTitle} onClose={onClose} onExtract={onExtract} />);
  return { onClose, onExtract };
}

describe('ExtractSelectionDialog', () => {
  it('previews the link label core saves when the title is cleared', () => {
    const start = JOURNAL.indexOf('## Trial 14');
    const end = JOURNAL.indexOf('\n\n## Trial 15');
    renderExtract({ kind: 'source_range', range: { start, end } }, undefined, '');

    fireEvent.change(screen.getByLabelText('New note title'), { target: { value: '' } });

    expect(screen.getByText('[Extract] (link)')).toBeTruthy();
  });

  it('extracts a Source selection by its offsets, titled from its heading', async () => {
    const start = JOURNAL.indexOf('## Trial 14');
    const end = JOURNAL.indexOf('\n\n## Trial 15');
    const { onExtract, onClose } = renderExtract({ kind: 'source_range', range: { start, end } });

    expect((screen.getByLabelText('New note title') as HTMLInputElement).value).toBe('Trial 14');
    expect(screen.getByText('[Trial 14] (link)')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Extract' }));

    await waitFor(() => expect(onExtract).toHaveBeenCalledWith({
      rangeStartUtf8Byte: utf8Length(JOURNAL.slice(0, start)),
      rangeEndUtf8Byte: utf8Length(JOURNAL.slice(0, end)),
      expectedText: '## Trial 14\n\nAngle 30°.',
      newTitle: 'Trial 14',
    }));
    expect(onClose).toHaveBeenCalled();
  });

  it('asks which occurrence to move when rendered text appears more than once', async () => {
    const { onExtract } = renderExtract({ kind: 'rendered_text', text: 'Angle 30°.' });

    expect(screen.getByText(/appears 2 times/)).toBeTruthy();
    const extractButton = screen.getByRole('button', { name: 'Extract' }) as HTMLButtonElement;
    expect(extractButton.disabled).toBe(true);

    fireEvent.click(screen.getAllByRole('radio')[1]);
    fireEvent.click(extractButton);

    const secondOccurrence = JOURNAL.lastIndexOf('Angle 30°.');
    await waitFor(() => expect(onExtract).toHaveBeenCalledWith(expect.objectContaining({
      rangeStartUtf8Byte: utf8Length(JOURNAL.slice(0, secondOccurrence)),
      expectedText: 'Angle 30°.',
    })));
  });

  it('refuses to guess when the rendered text is not in the markdown as written', () => {
    renderExtract({ kind: 'rendered_text', text: 'Café notes. Missing words' });

    expect(screen.getByRole('alert').textContent).toMatch(/could not be found/);
    expect((screen.getByRole('button', { name: 'Extract' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('stays open and shows the error when core refuses', async () => {
    const { onClose } = renderExtract(
      { kind: 'rendered_text', text: 'Café notes.' },
      vi.fn(async () => 'the note changed since the text was selected'),
    );

    fireEvent.click(screen.getByRole('button', { name: 'Extract' }));

    expect((await screen.findByText(/note changed/)).getAttribute('role')).toBe('alert');
    expect(onClose).not.toHaveBeenCalled();
  });
});
