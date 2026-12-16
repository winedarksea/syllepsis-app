import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Category, NoteDto } from '../types';
import { MetaPanel } from './MetaPanel';

vi.mock('../lib/api', () => ({
  api: {
    setNoteLock: vi.fn(async () => undefined),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24, confirmation_delay_hours: 24 })),
  },
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

vi.mock('../components/WorldLocationHelper', () => ({
  WorldLocationHelper: () => null,
}));

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-06-30T12:00:00'));
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('MetaPanel fields', () => {
  it('keeps all task dates as labeled native inputs, including empty dates', () => {
    const onChange = vi.fn();
    renderMetaPanel({ onChange });
    fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
    fireEvent.click(screen.getByRole('button', { name: /task dates/i }));

    const scheduled = screen.getByLabelText('Scheduled') as HTMLInputElement;
    expect(scheduled.type).toBe('date');
    expect(scheduled.value).toBe('');
    expect(screen.getByLabelText('Started')).toBeTruthy();
    expect(screen.getByLabelText('Due')).toBeTruthy();
    expect(screen.getByLabelText('Completed')).toBeTruthy();

    fireEvent.change(scheduled, { target: { value: '2026-07-01' } });
    expect(onChange.mock.calls[0][0].metadata.dates.scheduled).toEqual({ date: '2026-07-01' });
  });

  // Status, classification and book position moved to the property strip under the title.
  it('leaves status, classification and book position to the property strip', () => {
    renderMetaPanel();
    fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
    expect(screen.getByRole('button', { name: /workflow/i })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /classification/i })).toBeNull();
    expect(screen.queryByRole('button', { name: /place in book/i })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /workflow/i }));
    expect(screen.queryByRole('button', { name: /^done$/i })).toBeNull();
    expect(screen.getByRole('button', { name: /^important$/i })).toBeTruthy();
  });
});

describe('MetaPanel workflow controls', () => {
  it('states the values while closed and gives each kind of choice its own control', () => {
    const onChange = vi.fn();
    const note = noteDto();
    note.metadata.classification.starred = true;
    renderMetaPanel({ note, onChange });
    fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
    expect(screen.getByRole('button', { name: 'Location None' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Workflow Standard · Starred' }));

    expect(screen.getByRole('button', { name: 'Standard' }).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('switch', { name: 'Starred' }).getAttribute('aria-checked')).toBe('true');
    expect((screen.getByRole('combobox', { name: 'Editing lock' }) as HTMLSelectElement).selectedOptions[0].text).toBe('None');
    fireEvent.click(screen.getByRole('switch', { name: 'Archived' }));
    expect(onChange.mock.calls[0][0].metadata.lifecycle).toEqual({ archived: true });
    expect(onChange.mock.calls[0][0].metadata.classification.starred).toBe(true);
  });
});

describe('MetaPanel category combobox', () => {
  beforeEach(() => {
    vi.useRealTimers();
  });

  function openCategories() {
    fireEvent.click(screen.getByRole('button', { name: /details & metadata/i }));
    // Categories is the one section open at first.
    return screen.getByRole('combobox', { name: 'Add category' });
  }

  it('adds nothing when a typed name is left by blur or Tab', () => {
    const onChange = vi.fn();
    renderMetaPanel({ onChange, categories: [{ name: 'garden', long_name: 'Garden' } as Category] });
    const input = openCategories();
    fireEvent.change(input, { target: { value: 'kitchen' } });
    fireEvent.keyDown(input, { key: 'Tab' });
    fireEvent.blur(input);
    expect(onChange).not.toHaveBeenCalled();
  });

  it('creates a category only from the explicit Create option, and picks existing ones', () => {
    const onChange = vi.fn();
    renderMetaPanel({ onChange, categories: [{ name: 'garden', long_name: 'Garden' } as Category] });
    const input = openCategories();

    fireEvent.change(input, { target: { value: 'kitchen' } });
    fireEvent.click(screen.getByRole('option', { name: 'Create "kitchen"' }));
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ categories: ['kitchen'] }));

    fireEvent.change(input, { target: { value: 'gar' } });
    fireEvent.click(screen.getByRole('option', { name: 'garden' }));
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ categories: ['garden'] }));
    expect(onChange).toHaveBeenCalledTimes(2);
  });
});

function renderMetaPanel({
  note = noteDto(),
  onChange = vi.fn(),
  categories = [],
}: {
  note?: NoteDto;
  onChange?: (next: NoteDto) => void;
  categories?: Category[];
} = {}) {
  return render(
    <MetaPanel
      note={note}
      categories={categories}
      onChange={onChange}
      onPersistedChange={vi.fn()}
      saveBeforeLockChange={async () => true}
    />,
  );
}

function noteDto(): NoteDto {
  return {
    id: 'note-1',
    type: 'note',
    title: 'Task One',
    summary: 'Summary',
    body: 'Body',
    categories: [],
    sorted: false,
    metadata: {
      classification: {
        kind: 'todo',
        basis: 'none',
        checkability: 'none',
        stability: 'evolving',
        priority: 'standard',
        starred: false,
        stylistic_elements: [],
      },
      dates: {
        created: '2026-06-01T00:00:00Z',
        updated: '2026-06-01T00:00:00Z',
      },
      authorship: {},
      packs: {},
      kanban: {},
    },
  };
}
