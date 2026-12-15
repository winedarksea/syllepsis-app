// The grouped preview of a large import (importPreviewGroups.ts): each group's count and its first
// and last note, one group open at a time, and a category for the whole group or for the notes
// ticked in it.

import { useCallback, useMemo, useState } from 'react';
import { Icon } from '../../components/Icon';
import type { CategoryListing, ImportDuplicateMatch } from '../../types';
import { NoteboxCategoryPickerDialog } from '../notebox/NoteboxCategoryPickerDialog';
import { boundaryTitle, importPreviewGroups, IMPORT_PREVIEW_GROUPS_CONFIG, type ImportPreviewGroup } from './importPreviewGroups';
import { PreviewItemCard } from './PreviewItemCard';
import type { EditableImportItem } from './previewItemKeys';
import './ImportPreviewGroupList.css';

const EXPAND_ICON_SIZE = 18;

interface ImportPreviewGroupListProps {
  items: readonly EditableImportItem[];
  categories: readonly CategoryListing[];
  duplicateMatchesFor: (item: EditableImportItem) => ImportDuplicateMatch[];
  savedNoteIdsThisImport: ReadonlySet<string>;
  onChangeItem: (position: number, patch: Partial<EditableImportItem>) => void;
  onRemoveItem: (position: number) => void;
  /** Add `name` to the notes with these stable keys. */
  onAddCategory: (name: string, itemKeys: string[]) => void;
}

const NO_SELECTED_KEYS: ReadonlySet<string> = new Set();

function itemKeysOf(group: ImportPreviewGroup): string[] {
  return group.members.map(({ item }) => item.preview_item_key);
}

function notesText(count: number): string {
  return count === 1 ? '1 note' : `${count} notes`;
}

function GroupBoundaries({ group }: { group: ImportPreviewGroup }) {
  const first = group.members[0].item;
  const last = group.members[group.members.length - 1].item;
  return (
    <span className="ti-group__boundaries">
      <span>{boundaryTitle(first)}</span>
      {first !== last && <span>to {boundaryTitle(last)}</span>}
    </span>
  );
}

export function ImportPreviewGroupList({
  items, categories, duplicateMatchesFor, savedNoteIdsThisImport, onChangeItem, onRemoveItem, onAddCategory,
}: ImportPreviewGroupListProps) {
  const groups = useMemo(() => importPreviewGroups(items), [items]);
  const [openGroup, setOpenGroup] = useState<{ key: string; shownCount: number } | null>(null);
  // Ticks belong to the open group, so a category never reaches a note that is out of sight.
  const [selectedKeys, setSelectedKeys] = useState<ReadonlySet<string>>(NO_SELECTED_KEYS);
  const [categoryTargetKeys, setCategoryTargetKeys] = useState<string[] | null>(null);

  const toggleGroup = useCallback((key: string) => {
    setSelectedKeys(NO_SELECTED_KEYS);
    setOpenGroup((current) => (
      current?.key === key ? null : { key, shownCount: IMPORT_PREVIEW_GROUPS_CONFIG.cardsPerStep }
    ));
  }, []);
  const toggleSelected = (key: string) => setSelectedKeys((current) => {
    const next = new Set(current);
    if (!next.delete(key)) next.add(key);
    return next;
  });

  return (
    <>
      <ul className="ti-groups" aria-label="Groups in this preview">
        {groups.map((group) => {
          const open = openGroup?.key === group.key;
          const groupKeys = itemKeysOf(group);
          const selectedInGroup = open ? groupKeys.filter((key) => selectedKeys.has(key)) : [];
          const shownMembers = open ? group.members.slice(0, openGroup.shownCount) : [];
          const hiddenCount = open ? group.members.length - shownMembers.length : 0;
          return (
            <li key={group.key} className="ti-group">
              <div className="ti-group__header">
                <button type="button" className="ti-group__toggle" aria-expanded={open} onClick={() => toggleGroup(group.key)}>
                  <Icon name={open ? 'expand_less' : 'expand_more'} size={EXPAND_ICON_SIZE} />
                  <span className="ti-group__label">{group.label}</span>
                  <span className="ti-group__count">{notesText(group.members.length)}</span>
                  <GroupBoundaries group={group} />
                </button>
                <button
                  type="button"
                  className="btn btn--sm"
                  aria-label={`Add category to all ${notesText(group.members.length)} in ${group.label}`}
                  onClick={() => setCategoryTargetKeys(groupKeys)}
                >
                  Add category…
                </button>
              </div>
              {open && (
                <>
                  <div className="ti-group__selection" role="toolbar" aria-label={`Selected notes in ${group.label}`}>
                    <span role="status">{selectedInGroup.length} selected</span>
                    <button
                      type="button"
                      className="btn btn--sm btn--ghost"
                      onClick={() => setSelectedKeys(selectedInGroup.length > 0
                        ? NO_SELECTED_KEYS
                        : new Set(shownMembers.map(({ item }) => item.preview_item_key)))}
                    >
                      {selectedInGroup.length > 0 ? 'Clear selection' : 'Select shown'}
                    </button>
                    <button
                      type="button"
                      className="btn btn--sm"
                      disabled={selectedInGroup.length === 0}
                      onClick={() => setCategoryTargetKeys(selectedInGroup)}
                    >
                      Add category to selected…
                    </button>
                  </div>
                  <div className="ti-preview-list">
                    {shownMembers.map(({ item, position }) => (
                      <PreviewItemCard
                        key={item.preview_item_key}
                        item={item}
                        displayNumber={position + 1}
                        compact
                        selection={{
                          selected: selectedKeys.has(item.preview_item_key),
                          onToggle: () => toggleSelected(item.preview_item_key),
                        }}
                        duplicateMatches={duplicateMatchesFor(item)}
                        savedNoteIdsThisImport={savedNoteIdsThisImport}
                        onChange={(patch) => onChangeItem(position, patch)}
                        onRemove={() => onRemoveItem(position)}
                      />
                    ))}
                  </div>
                  {hiddenCount > 0 && (
                    <button
                      type="button"
                      className="btn ti-show-all"
                      onClick={() => setOpenGroup({
                        key: group.key, shownCount: openGroup.shownCount + IMPORT_PREVIEW_GROUPS_CONFIG.cardsPerStep,
                      })}
                    >
                      Show more ({hiddenCount} left)
                    </button>
                  )}
                </>
              )}
            </li>
          );
        })}
      </ul>
      {categoryTargetKeys && (
        <NoteboxCategoryPickerDialog
          purpose="add-category"
          noteCount={categoryTargetKeys.length}
          categories={categories}
          onChoose={(category) => {
            onAddCategory(category.name, categoryTargetKeys);
            setCategoryTargetKeys(null);
            setSelectedKeys(NO_SELECTED_KEYS);
          }}
          onDismiss={() => setCategoryTargetKeys(null)}
        />
      )}
    </>
  );
}
