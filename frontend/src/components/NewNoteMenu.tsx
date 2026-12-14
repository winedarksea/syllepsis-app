// The one creation control per area: "New note" plus a menu of the other types (quote, to-do,
// table, drawing, picture...). Shared by the sidebar footer and the Notebox header so both offer
// the same choices in the same words. "New note" keeps the immediate-body-focus behaviour of
// createNoteAndOpenEditor; the caller decides what each choice does.

import { useMemo } from 'react';
import type { ClassificationKind, ObjectType } from '../types';
import { APP_SHORTCUTS, labelWithShortcut } from '../lib/appShortcuts';
import { Icon } from './Icon';
import { OverflowMenu, type OverflowMenuEntry } from './OverflowMenu';
import './NewNoteMenu.css';

const NEW_NOTE_MENU_ICON_SIZE = 18;

interface NewNoteMenuChoice {
  type: ObjectType;
  classification?: ClassificationKind;
  label: string;
  icon: string;
}

// Object types a user can create directly. (Commentary is produced by AI tools.) Every entry reads
// "New <type>" in sentence case, with an icon.
const NEW_NOTE_MENU_CHOICES: readonly NewNoteMenuChoice[] = [
  { type: 'note', classification: 'note', label: 'New note', icon: 'edit_note' },
  { type: 'note', classification: 'quote', label: 'New quote', icon: 'format_quote' },
  { type: 'note', classification: 'reference', label: 'New reference', icon: 'bookmark' },
  { type: 'note', classification: 'todo', label: 'New to-do', icon: 'checklist' },
  { type: 'note', classification: 'qa', label: 'New Q & A', icon: 'help' },
  { type: 'table', label: 'New table', icon: 'table' },
  { type: 'note', classification: 'code', label: 'New code note', icon: 'code' },
];

export interface NewNoteMenuProps {
  onCreateNote: (type: ObjectType, classification?: ClassificationKind) => void;
  onNewDrawing: () => void;
  onImportImage: () => void;
  /** Sidebar footer: full width, "New note", menu opens upward. Header: compact, "New" (only the
   *  plus on narrow phones), menu opens downward. */
  placement: 'sidebar' | 'header';
}

export function NewNoteMenu({ onCreateNote, onNewDrawing, onImportImage, placement }: NewNoteMenuProps) {
  const menuEntries = useMemo<OverflowMenuEntry[]>(() => [
    ...NEW_NOTE_MENU_CHOICES.map((choice) => ({
      key: `${choice.type}-${choice.classification ?? 'storage'}`,
      label: choice.label,
      icon: choice.icon,
      onSelect: () => onCreateNote(choice.type, choice.classification),
    })),
    { type: 'separator', key: 'files-separator' },
    { key: 'drawing', label: 'New drawing', icon: 'draw', onSelect: onNewDrawing },
    { key: 'image', label: 'Import image…', icon: 'image', onSelect: onImportImage },
  ], [onCreateNote, onNewDrawing, onImportImage]);

  return (
    <div className={`new-note-menu new-note-menu--${placement}`}>
      <button
        type="button"
        className="btn btn--primary new-note-menu__primary"
        aria-label="New note"
        title={labelWithShortcut('New note', APP_SHORTCUTS.newNote.id)}
        onClick={() => onCreateNote('note', 'note')}
      >
        <Icon name="add" slot="new" size={NEW_NOTE_MENU_ICON_SIZE} />
        {/* A header keeps its title row to one line with the shorter label. */}
        <span className="new-note-menu__label">{placement === 'header' ? 'New' : 'New note'}</span>
      </button>
      <OverflowMenu
        items={menuEntries}
        className="new-note-menu__more"
        triggerClassName="btn btn--primary btn--icon new-note-menu__caret"
        triggerAriaLabel="Create another type"
        triggerTitle="Create another type"
        triggerContent={<Icon name="expand_more" size={NEW_NOTE_MENU_ICON_SIZE} />}
        menuAriaLabel="Create"
        menuClassName="new-note-menu__popover"
      />
    </div>
  );
}
