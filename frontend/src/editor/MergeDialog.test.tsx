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
