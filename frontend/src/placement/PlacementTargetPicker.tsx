// "After note" target picker: suggestions first, then a filter box over the book's placeable
// notes grouped by chapter. ARIA combobox + listbox: focus stays in the filter, arrow keys move
// the active row and choose it (selection follows focus; the preview request is debounced).

import { useEffect, useId, useMemo, useState, type KeyboardEvent, type RefObject } from 'react';
import type { PlacementAnchor, PlacementTargetNote } from '../types/placement';
import { PLACEMENT_DIALOG_CONFIG } from './placementDialogConfig';
import {
  SUGGESTIONS_GROUP_HEADING, filterPlacementTargets, suggestionTargetOptions,
  type PlacementTargetGroup, type PlacementTargetOption,
} from './placementTargetFiltering';

interface PlacementTargetPickerProps {
  anchors: readonly PlacementAnchor[];
  /** Null while the book's targets are still loading. */
  targets: readonly PlacementTargetNote[] | null;
  selectedNoteId: string | null;
  onChoose: (noteId: string) => void;
  filterInputRef?: RefObject<HTMLInputElement | null>;
  disabled?: boolean;
}

function optionDomId(listboxId: string, option: PlacementTargetOption): string {
  return `${listboxId}-${option.optionKey.replace(/[^A-Za-z0-9_-]/g, '_')}`;
}

function nextOptionIndex(key: string, currentIndex: number, optionCount: number): number | null {
  if (optionCount === 0) return null;
  switch (key) {
    case 'ArrowDown': return currentIndex < 0 ? 0 : Math.min(currentIndex + 1, optionCount - 1);
    case 'ArrowUp': return currentIndex < 0 ? optionCount - 1 : Math.max(currentIndex - 1, 0);
    case 'Home': return 0;
    case 'End': return optionCount - 1;
    default: return null;
  }
}

export function PlacementTargetPicker({
  anchors, targets, selectedNoteId, onChoose, filterInputRef, disabled,
}: PlacementTargetPickerProps) {
  const listboxId = useId();
  const [query, setQuery] = useState('');
  const filtered = useMemo(
    () => filterPlacementTargets(targets ?? [], query, PLACEMENT_DIALOG_CONFIG.targetListMaxVisibleRows),
    [targets, query],
  );
  const groups = useMemo<PlacementTargetGroup[]>(() => {
    const suggestionOptions = suggestionTargetOptions(anchors);
    const suggestionGroup = suggestionOptions.length
      ? [{ groupKey: 'suggestions', heading: SUGGESTIONS_GROUP_HEADING, options: suggestionOptions }]
      : [];
    return [...suggestionGroup, ...filtered.groups];
  }, [anchors, filtered.groups]);
  const flatOptions = useMemo(() => groups.flatMap((group) => group.options), [groups]);

  // Which row of the chosen note is highlighted (a note can be listed twice).
  const [activeOptionKey, setActiveOptionKey] = useState<string | null>(null);
  const activeOption = flatOptions.find((option) => option.optionKey === activeOptionKey && option.noteId === selectedNoteId)
    ?? flatOptions.find((option) => option.noteId === selectedNoteId)
    ?? null;
  const activeIndex = activeOption ? flatOptions.indexOf(activeOption) : -1;
  const activeDomId = activeOption ? optionDomId(listboxId, activeOption) : undefined;

  useEffect(() => {
    if (activeDomId) document.getElementById(activeDomId)?.scrollIntoView?.({ block: 'nearest' });
  }, [activeDomId]);

  const choose = (option: PlacementTargetOption) => {
    setActiveOptionKey(option.optionKey);
    onChoose(option.noteId);
  };

  const handleFilterKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'Enter') {
      // Never submit or commit from the filter: Enter only confirms the highlighted row.
      event.preventDefault();
      return;
    }
    const nextIndex = nextOptionIndex(event.key, activeIndex, flatOptions.length);
    if (nextIndex === null) return;
    event.preventDefault();
    choose(flatOptions[nextIndex]);
  };

  return (
    <div className="placement-target-picker">
      <label className="placement-field-label" htmlFor={`${listboxId}-filter`}>After which note</label>
      <input
        id={`${listboxId}-filter`}
        ref={filterInputRef}
        className="placement-target-filter"
        type="search"
        role="combobox"
        aria-expanded="true"
        aria-autocomplete="list"
        aria-controls={listboxId}
        aria-activedescendant={activeDomId}
        value={query}
        onChange={(event) => setQuery(event.target.value)}
        onKeyDown={handleFilterKeyDown}
        placeholder="Filter notes in the book…"
        disabled={disabled}
        autoComplete="off"
      />
      <div id={listboxId} role="listbox" aria-label="Notes to place after" className="placement-target-list">
        {groups.map((group) => (
          <div key={group.groupKey} role="group" aria-labelledby={`${listboxId}-${group.groupKey}`}>
            <div id={`${listboxId}-${group.groupKey}`} role="presentation" className="placement-target-group-heading">
              {group.heading}
            </div>
            {group.options.map((option) => {
              const isActive = option === activeOption;
              return (
                <div
                  key={option.optionKey}
                  id={optionDomId(listboxId, option)}
                  role="option"
                  aria-selected={isActive}
                  aria-disabled={disabled || undefined}
                  className={`placement-target-option${isActive ? ' placement-target-option--selected' : ''}`}
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={() => { if (!disabled) choose(option); }}
                >
                  <span className="placement-target-option__title">{option.label}</span>
                  {option.source === 'suggestion' && option.chapterPathText && (
                    <span className="placement-target-option__path">{option.chapterPathText}</span>
                  )}
                </div>
              );
            })}
          </div>
        ))}
      </div>
      <PlacementTargetListFooter
        targetsLoaded={targets !== null}
        totalTargets={targets?.length ?? 0}
        matchedCount={filtered.matchedCount}
        shownCount={filtered.shownCount}
        query={query}
      />
    </div>
  );
}

function PlacementTargetListFooter({ targetsLoaded, totalTargets, matchedCount, shownCount, query }: {
  targetsLoaded: boolean; totalTargets: number; matchedCount: number; shownCount: number; query: string;
}) {
  let text: string | null = null;
  if (!targetsLoaded) text = 'Loading the notes in the book…';
  else if (totalTargets === 0) text = 'No notes are in the book yet. Choose “Under heading” to start a chapter.';
  else if (matchedCount === 0) text = `No notes in the book match “${query.trim()}”.`;
  else if (shownCount < matchedCount) text = `Showing ${shownCount} of ${matchedCount} notes. Type to narrow the list.`;
  if (!text) return null;
  return <p className="placement-hint">{text}</p>;
}
