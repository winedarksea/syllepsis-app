import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SettingsDirtyReportContext, useAggregateSettingsDirty, useSectionDraft } from './useSectionDraft';

function DraftField({ label }: { label: string }) {
  const { draft, setDraft } = useSectionDraft('saved', async () => {}, () => {});
  return <input aria-label={label} value={draft} onChange={(event) => setDraft(event.target.value)} />;
}

function SettingsHarness({ onDirtyChange }: { onDirtyChange: (dirty: boolean) => void }) {
  const report = useAggregateSettingsDirty(onDirtyChange);
  const [showSecond, setShowSecond] = useState(true);
  return (
    <SettingsDirtyReportContext.Provider value={report}>
      <DraftField label="First" />
      {showSecond && <DraftField label="Second" />}
      <button type="button" onClick={() => setShowSecond(false)}>Hide second</button>
    </SettingsDirtyReportContext.Provider>
  );
}

afterEach(() => {
  cleanup();
});

describe('useAggregateSettingsDirty', () => {
  it('reports dirty while any section draft differs from its saved value', () => {
    const onDirtyChange = vi.fn();
    render(<SettingsHarness onDirtyChange={onDirtyChange} />);
    expect(onDirtyChange).toHaveBeenLastCalledWith(false);

    fireEvent.change(screen.getByLabelText('First'), { target: { value: 'edited' } });
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);

    fireEvent.change(screen.getByLabelText('Second'), { target: { value: 'edited' } });
    fireEvent.change(screen.getByLabelText('First'), { target: { value: 'saved' } });
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);

    fireEvent.change(screen.getByLabelText('Second'), { target: { value: 'saved' } });
    expect(onDirtyChange).toHaveBeenLastCalledWith(false);
  });

  it('stops counting a dirty draft once its section unmounts', () => {
    const onDirtyChange = vi.fn();
    render(<SettingsHarness onDirtyChange={onDirtyChange} />);
    fireEvent.change(screen.getByLabelText('Second'), { target: { value: 'edited' } });
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);

    fireEvent.click(screen.getByRole('button', { name: 'Hide second' }));
    expect(onDirtyChange).toHaveBeenLastCalledWith(false);
  });

  it('works without a reporting host', () => {
    render(<DraftField label="Alone" />);
    fireEvent.change(screen.getByLabelText('Alone'), { target: { value: 'edited' } });
    expect((screen.getByLabelText('Alone') as HTMLInputElement).value).toBe('edited');
  });
});
