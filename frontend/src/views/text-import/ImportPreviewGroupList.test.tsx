// A large preview as groups: counts and boundaries, one group open at a time, and a category for a
// whole group or for the ticked notes.

import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ImportPreviewGroupList } from './ImportPreviewGroupList';
import { importPreviewGroups, IMPORT_PREVIEW_GROUPS_CONFIG } from './importPreviewGroups';
import { toEditableImportItems, type EditableImportItem } from './previewItemKeys';
import { previewItem } from './textImportTestFixtures';

afterEach(cleanup);

const HUNDREDS_OF_SECTIONS = 300;
// Role queries walk every button, which is slow in jsdom; only the count needs hundreds of groups.
const FEW_SECTIONS = 4;
const NOTES_PER_SECTION = 3;

function itemsInSections(sectionCount = FEW_SECTIONS): EditableImportItem[] {
  return toEditableImportItems(Array.from({ length: sectionCount * NOTES_PER_SECTION }, (_, index) => ({
    ...previewItem(index, `Note ${index}`), category_context: `section-${Math.floor(index / NOTES_PER_SECTION)}`,
  })), 1);
}

function renderGroups(items: EditableImportItem[]) {
  const onAddCategory = vi.fn();
  const onChangeItem = vi.fn();
  render(
    <ImportPreviewGroupList
      items={items}
      categories={[]}
      duplicateMatchesFor={() => []}
      savedNoteIdsThisImport={new Set()}
      onChangeItem={onChangeItem}
      onRemoveItem={vi.fn()}
      onAddCategory={onAddCategory}
    />,
  );
  return { onAddCategory, onChangeItem };
}

const toggleOf = (label: RegExp) => screen.getByRole('button', { name: label, expanded: false });
function chooseCategory(name: string) {
  const dialog = screen.getByRole('dialog');
  fireEvent.change(within(dialog).getByRole('combobox'), { target: { value: name } });
  fireEvent.click(within(dialog).getByRole('button', { name: 'Add category' }));
}

describe('ImportPreviewGroupList', () => {
  it('lists hundreds of sections without rendering a card', () => {
    renderGroups(itemsInSections(HUNDREDS_OF_SECTIONS));
    expect(document.querySelectorAll('.ti-group')).toHaveLength(HUNDREDS_OF_SECTIONS);
    expect(document.querySelectorAll('.ti-preview-item')).toHaveLength(0);
  });

  it('shows where a group starts and ends, and only the open group\'s cards', () => {
    renderGroups(itemsInSections());
    const second = toggleOf(/^\S* ?#section-1 ?3 notes/);
    expect(second.textContent).toContain('Note 3');
    expect(second.textContent).toContain('to Note 5');
    fireEvent.click(second);
    expect(document.querySelectorAll('.ti-preview-item')).toHaveLength(NOTES_PER_SECTION);
    fireEvent.click(toggleOf(/#section-2 ?3 notes/));
    expect(document.querySelectorAll('.ti-preview-item')).toHaveLength(NOTES_PER_SECTION);
    expect(screen.getByRole('checkbox', { name: 'Select note 7' })).toBeTruthy();
  });

  it('adds a category to a whole group, or only to the ticked notes', () => {
    const { onAddCategory } = renderGroups(itemsInSections());
    fireEvent.click(screen.getByRole('button', { name: 'Add category to all 3 notes in #section-1' }));
    chooseCategory('setup');
    expect(onAddCategory).toHaveBeenLastCalledWith('setup', ['1:3', '1:4', '1:5']);

    fireEvent.click(toggleOf(/#section-1 ?3 notes/));
    fireEvent.click(screen.getByRole('checkbox', { name: 'Select note 5' }));
    fireEvent.click(screen.getByRole('button', { name: 'Add category to selected…' }));
    chooseCategory('cables');
    expect(onAddCategory).toHaveBeenLastCalledWith('cables', ['1:4']);
  });

  it('edits a note by its position in the whole preview', () => {
    const { onChangeItem } = renderGroups(itemsInSections());
    fireEvent.click(toggleOf(/#section-1 ?3 notes/));
    fireEvent.click(screen.getAllByTitle('Edit')[1]);
    fireEvent.change(screen.getByDisplayValue('Note 4'), { target: { value: 'Renamed' } });
    expect(onChangeItem).toHaveBeenCalledWith(4, { title: 'Renamed' });
  });

  it('groups text without headings into runs', () => {
    const { notesPerRun } = IMPORT_PREVIEW_GROUPS_CONFIG;
    const items = toEditableImportItems(Array.from({ length: notesPerRun + 1 }, (_, index) => previewItem(index, `Note ${index}`)), 1);
    expect(importPreviewGroups(items).map((group) => [group.label, group.members.length]))
      .toEqual([[`Notes 1–${notesPerRun}`, notesPerRun], [`Notes ${notesPerRun + 1}–${notesPerRun + 1}`, 1]]);
  });
});
