import { describe, expect, it } from 'vitest';
import type { GraphAnalysisNode, NoteStatus, Priority } from '../types';
import {
  filterKanbanNodes,
  groupKanbanNodes,
  kanbanCardColorClass,
  kanbanCardHeading,
  kanbanDropStatusForSection,
  kanbanSectionForStatus,
} from './kanbanModel';

describe('kanban model', () => {
  it('groups statuses into the three visible sections', () => {
    expect(kanbanSectionForStatus(undefined)).toBe('todo');
    expect(kanbanSectionForStatus('open')).toBe('todo');
    expect(kanbanSectionForStatus('deferred')).toBe('todo');
    expect(kanbanSectionForStatus('needs_clarification')).toBe('todo');
    expect(kanbanSectionForStatus('active')).toBe('active');
    expect(kanbanSectionForStatus('done')).toBe('done');
    expect(kanbanSectionForStatus('cancelled')).toBe('done');
  });

  it('orders done notes before cancelled notes', () => {
    const grouped = groupKanbanNodes([
      node('cancelled task', 'cancelled', ['work'], 'standard', '2024-01-03T00:00:00Z'),
      node('done task', 'done', ['work'], 'standard', '2024-01-01T00:00:00Z'),
    ]);

    expect(grouped.done.map((entry) => entry.status)).toEqual(['done', 'cancelled']);
  });

  it('filters no-status cards, categories with any selected match, and priorities', () => {
    const nodes = [
      node('none', undefined, ['work'], 'standard'),
      node('mixed category', 'open', ['home', 'work'], 'important'),
      node('other priority', 'open', ['home'], 'core'),
    ];

    const filtered = filterKanbanNodes(nodes, {
      selectedCategories: ['work'],
      selectedPriorities: ['important'],
      showNoStatus: false,
    });

    expect(filtered.map((entry) => entry.title)).toEqual(['mixed category']);
  });

  it('keeps uncategorized notes visible while a category filter is active', () => {
    const nodes = [
      node('bare', 'open', [], 'standard'),
      node('work', 'open', ['work'], 'standard'),
      node('home', 'open', ['home'], 'standard'),
    ];

    const filtered = filterKanbanNodes(nodes, {
      selectedCategories: ['work'],
      selectedPriorities: ['standard'],
      showNoStatus: true,
    });

    expect(filtered.map((entry) => entry.title)).toEqual(['bare', 'work']);
  });

  it('leaves a status unchanged when dropped into the section it already occupies', () => {
    expect(kanbanDropStatusForSection('deferred', 'todo')).toBeNull();
    expect(kanbanDropStatusForSection(undefined, 'todo')).toBeNull();
    expect(kanbanDropStatusForSection('cancelled', 'done')).toBeNull();
    expect(kanbanDropStatusForSection('done', 'done')).toBeNull();
    expect(kanbanDropStatusForSection('active', 'active')).toBeNull();
  });

  it('maps a drop into a different section to that section drop status', () => {
    expect(kanbanDropStatusForSection('deferred', 'active')).toBe('active');
    expect(kanbanDropStatusForSection('active', 'todo')).toBe('open');
    expect(kanbanDropStatusForSection('open', 'done')).toBe('done');
  });

  it('returns stable color classes for each color mode', () => {
    const categoryPalette = new Map([['work', 2]]);
    const entry = node('task', 'open', ['work'], 'core');

    expect(kanbanCardColorClass(entry, 'category', categoryPalette)).toBe('kb-card--category-2');
    expect(kanbanCardColorClass(entry, 'importance', categoryPalette)).toBe('kb-card--priority-core');
    expect(kanbanCardColorClass(entry, 'classification', categoryPalette)).toMatch(/^kb-card--classification-/);
  });
});

describe('kanbanCardHeading', () => {
  it('names an untitled card by its opening line instead of "(untitled)"', () => {
    const untitled = { ...node('(untitled)', 'open', [], 'standard'), body_first_line: 'Call the plumber about the boiler' };
    expect(kanbanCardHeading(untitled)).toEqual({ title: 'Call the plumber about the boiler', titleIsSummary: false });
  });

  it('prefers the summary, and says so, so the card does not repeat it', () => {
    const summarized = { ...node('', 'open', [], 'standard'), summary: 'Boiler service', body_first_line: 'Call the plumber' };
    expect(kanbanCardHeading(summarized)).toEqual({ title: 'Boiler service', titleIsSummary: true });
  });

  it('keeps a real title', () => {
    const titled = { ...node('Boiler', 'open', [], 'standard'), summary: 'Annual service', body_first_line: 'Call' };
    expect(kanbanCardHeading(titled)).toEqual({ title: 'Boiler', titleIsSummary: false });
  });
});

function node(
  title: string,
  status: NoteStatus | undefined,
  categories: string[],
  priority: Priority,
  updated = '2024-01-01T00:00:00Z',
): GraphAnalysisNode {
  return {
    id: title,
    type: 'note',
    title,
    cluster_id: null,
    summary: '',
    body_first_line: '',
    categories,
    status,
    classification: 'todo',
    priority,
    starred: false,
    created: '2024-01-01T00:00:00Z',
    updated,
    x: 0,
    y: 0,
    outlier: false,
    no_semantic_signal: false,
  };
}
