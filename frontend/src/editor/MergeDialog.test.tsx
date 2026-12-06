import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MergeDialog } from './MergeDialog';
import { SplitDialog } from './SplitDialog';
import { lockedNote, unlockedNote } from './editorTestFixtures';

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

afterEach(cleanup);

const TARGET = unlockedNote({ id: 'target', title: 'Target' });

describe('MergeDialog', () => {
  it('hides lifecycle-locked and PIN-locked notes', () => {
    const plain = unlockedNote({ id: 'plain', title: 'Plain source' });
    const gated = { ...lockedNote(), id: 'gated', title: 'Gated source' };
    gated.metadata = { ...gated.metadata, lifecycle: { lock: 'fact_check_gate' } };
    const pinLocked = unlockedNote({ id: 'pin', title: 'PIN source', pin_locked: true });
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[plain, { ...lockedNote(), title: 'Delayed source' }, gated, pinLocked]}
        onClose={vi.fn()}
        onMerge={vi.fn()}
      />,
    );

    expect(screen.getByText('Plain source')).toBeTruthy();
    expect(screen.queryByText('Delayed source')).toBeNull();
    expect(screen.queryByText('Gated source')).toBeNull();
    expect(screen.queryByText('PIN source')).toBeNull();
  });

  it('stays open and shows the error when core refuses the merge', async () => {
    const onClose = vi.fn();
    const onMerge = vi.fn(async () => "Locked: 'Plain source' has a lifecycle lock");
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[unlockedNote({ id: 'plain', title: 'Plain source' })]}
        onClose={onClose}
        onMerge={onMerge}
      />,
    );

    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.click(screen.getByRole('button', { name: /Merge 1/ }));

    expect((await screen.findByRole('alert')).textContent).toMatch(/Locked: 'Plain source'/);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('keeps notes selected under an earlier query visible as removable chips', async () => {
    const onMerge = vi.fn(async () => null);
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[
          unlockedNote({ id: 'apple', title: 'Apple notes' }),
          unlockedNote({ id: 'pear', title: 'Pear notes' }),
          unlockedNote({ id: 'untitled', title: '', body: '\nFirst line of body\nmore' }),
        ]}
        onClose={vi.fn()}
        onMerge={onMerge}
      />,
    );

    const search = screen.getByPlaceholderText('Search notes to merge...');
    fireEvent.change(search, { target: { value: 'apple' } });
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.change(search, { target: { value: 'untitled' } });
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.change(search, { target: { value: 'pear' } });

    const chips = screen.getByLabelText('Notes selected to merge');
    expect(chips.textContent).toContain('Apple notes');
    expect(chips.textContent).toContain('First line of body');

    fireEvent.click(screen.getByRole('button', { name: 'Remove Apple notes from merge' }));
    expect(screen.getByLabelText('Notes selected to merge').textContent).not.toContain('Apple notes');
    fireEvent.click(screen.getByRole('button', { name: /Merge 1/ }));
    await waitFor(() => expect(onMerge).toHaveBeenCalledWith(['untitled']));
  });

  it('closes after a successful merge', async () => {
    const onClose = vi.fn();
    render(
      <MergeDialog
        target={TARGET}
        allNotes={[unlockedNote({ id: 'plain', title: 'Plain source' })]}
        onClose={onClose}
        onMerge={async () => null}
      />,
    );
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.click(screen.getByRole('button', { name: /Merge 1/ }));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  });
});

describe('SplitDialog', () => {
  it('sends core a UTF-8 byte offset for the cut the preview shows', async () => {
    const onSplit = vi.fn(async () => null);
    const body = 'café ☕ naïve tail';
    render(<SplitDialog body={body} defaultOffset={'café ☕'.length} onClose={vi.fn()} onSplit={onSplit} />);

    expect(screen.getByText('café ☕')).toBeTruthy();
    expect(screen.getByText('naïve tail')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    await waitFor(() => expect(onSplit).toHaveBeenCalledWith(new TextEncoder().encode('café ☕').length, undefined));
  });

  it('stays open and shows the error when core refuses the split', async () => {
    const onClose = vi.fn();
    render(
      <SplitDialog
        body="alpha beta"
        defaultOffset={5}
        onClose={onClose}
        onSplit={async () => 'Locked: note is PIN-locked'}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    expect((await screen.findByRole('alert')).textContent).toMatch(/PIN-locked/);
    expect(onClose).not.toHaveBeenCalled();
  });
});
