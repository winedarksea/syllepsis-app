// The notes an import into this book would touch. Edits made here lead, each with its own choice
// (Skip unless changed); updates and new notes are closed counts that open into checklists.

import { useState } from 'react';
import { DisclosureRow, ValueSelectRow } from '../../components/ValueRow';
import { noteCountText } from '../../lib/noteCountText';
import type { CategoryMapping, ImportNotePreview, NoteResolution } from '../../types';
import { RESOLUTION_LABELS, type PackImportChoices, type PackImportPlan } from './packImportPlan';

const CREATE_CATEGORY = '';

interface Props {
  plan: PackImportPlan;
  choices: PackImportChoices;
  onToggleNote: (noteId: string) => void;
  onResolutionChange: (noteId: string, resolution: NoteResolution) => void;
  categorySuggestions: CategoryMapping[];
  categoryMap: Readonly<Record<string, string>>;
  onCategoryMappingChange: (incoming: string, local: string) => void;
  localCategories: string[];
}

function titleOf(note: ImportNotePreview): string {
  return note.title || '(untitled)';
}

function NoteChecklistRow({ label, notes, leftOutNoteIds, onToggleNote }: {
  label: string;
  notes: ImportNotePreview[];
  leftOutNoteIds: ReadonlySet<string>;
  onToggleNote: (noteId: string) => void;
}) {
  const [open, setOpen] = useState(false);
  if (notes.length === 0) return null;
  const leftOut = notes.filter((note) => leftOutNoteIds.has(note.id)).length;
  return (
    <DisclosureRow
      label={label}
      value={leftOut === 0 ? 'All' : `${leftOut} left out`}
      open={open}
      onToggle={() => setOpen((wasOpen) => !wasOpen)}
    >
      {notes.map((note) => (
        <label key={note.id} className="pack-check-row">
          <input type="checkbox" checked={!leftOutNoteIds.has(note.id)} onChange={() => onToggleNote(note.id)} />
          <span>{titleOf(note)}</span>
        </label>
      ))}
    </DisclosureRow>
  );
}

export function PackMergeReview({
  plan, choices, onToggleNote, onResolutionChange, categorySuggestions, categoryMap, onCategoryMappingChange, localCategories,
}: Props) {
  const [mappingOpen, setMappingOpen] = useState(false);
  const created = categorySuggestions.filter(({ incoming }) => !categoryMap[incoming]).length;
  return (
    <div className="pack-review" role="group" aria-label="Review changes">
      <h3 className="pack-field__label">Review changes</h3>
      <div className="value-rows">
        {plan.locallyEdited.map((note) => (
          <ValueSelectRow
            key={note.id}
            label={titleOf(note)}
            value={choices.resolutions[note.id] ?? 'skip'}
            onChange={(resolution: NoteResolution) => onResolutionChange(note.id, resolution)}
            // Only what core will honor for this note is offered.
            options={note.available_resolutions.map((value) => ({ value, label: RESOLUTION_LABELS[value] }))}
            description={note.locked ? 'Locked in this book' : 'Edited in this book'}
          />
        ))}
        <NoteChecklistRow
          label={`${noteCountText(plan.updates.length)} to update`}
          notes={plan.updates} leftOutNoteIds={choices.leftOutNoteIds} onToggleNote={onToggleNote}
        />
        <NoteChecklistRow
          label={plan.newNotes.length === 1 ? '1 new note' : `${plan.newNotes.length} new notes`}
          notes={plan.newNotes} leftOutNoteIds={choices.leftOutNoteIds} onToggleNote={onToggleNote}
        />
        {categorySuggestions.length > 0 && (
          <DisclosureRow
            label="Category mapping"
            value={created === 0 ? 'All matched' : `${created} new`}
            open={mappingOpen}
            onToggle={() => setMappingOpen((open) => !open)}
          >
            {categorySuggestions.map(({ incoming }) => (
              <ValueSelectRow
                key={incoming}
                label={`#${incoming}`}
                value={categoryMap[incoming] ?? CREATE_CATEGORY}
                onChange={(local: string) => onCategoryMappingChange(incoming, local)}
                options={[
                  { value: CREATE_CATEGORY, label: `Create #${incoming}` },
                  ...localCategories.map((local) => ({ value: local, label: `#${local}` })),
                ]}
              />
            ))}
          </DisclosureRow>
        )}
      </div>
    </div>
  );
}
