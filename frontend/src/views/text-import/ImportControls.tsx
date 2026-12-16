// The Import form, in the order the writer decides things: the text, whose writing it is, how it is
// split, where the notes go. Detection rules stay closed under Split settings; Preview and Import
// are ImportActions, which a phone keeps on screen below the form.

import { useId, useState } from 'react';
import { Icon } from '../../components/Icon';
import { DisclosureRow, ValueSelectRow } from '../../components/ValueRow';
import type { Category, NoteDto, PluginDescriptor, TextImportOptions, TextImportSplitMode } from '../../types';
import { ImportAttributionFields } from './ImportAttributionFields';
import { ImportKeepAsReferenceField } from './ImportKeepAsReferenceField';
import { ImportRecoveryCopyLine } from './ImportRecoveryCopyLine';
import { ImportSplitSettings } from './ImportSplitSettings';
import { SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON, type ImportSourceChoice } from './importSourceChoice';
import './ImportControls.css';

export const TEXT_SOURCE = 'text';
export const TEXT_FILE_FORMATS_LABEL = 'Text and Markdown files · .txt, .md';

const SPLIT_MODES: { value: TextImportSplitMode; label: string }[] = [
  { value: 'smart', label: 'Smart blocks' },
  { value: 'outline', label: 'Outline (indented)' },
  { value: 'paragraph', label: 'Paragraphs' },
  { value: 'non_empty_line', label: 'Lines' },
  { value: 'one_note', label: 'One note' },
];

export type PlacementMode = 'unsorted' | 'category' | 'after_note';

const PLACEMENT_DESCRIPTION_ID = 'ti-placement-description';

const PLACEMENTS: { value: PlacementMode; label: string }[] = [
  { value: 'unsorted', label: 'Review first' },
  { value: 'category', label: 'Start in a category' },
  { value: 'after_note', label: 'After a note' },
];

const PLACEMENT_EFFECTS: Record<PlacementMode, string> = {
  unsorted: 'Notes wait in the Notebox. Text under a detected heading follows its section.',
  category: 'Notes go into the book, at the start of the category.',
  after_note: 'Notes go into the book, right after the note you choose.',
};

interface ImportControlsProps {
  source: string;
  importPlugins: PluginDescriptor[];
  activePlugin: PluginDescriptor | null;
  onSourceChange: (source: string) => void;
  sourceText: string;
  /** The text came from a file the writer still has. */
  sourceTextIsFromFile: boolean;
  onSourceTextChange: (text: string) => void;
  onChooseFile: () => void;
  options: TextImportOptions;
  onOptionChange: <K extends keyof TextImportOptions>(key: K, value: TextImportOptions[K]) => void;
  placementMode: PlacementMode;
  onPlacementModeChange: (mode: PlacementMode) => void;
  placementCategory: string;
  onPlacementCategoryChange: (category: string) => void;
  placementNoteId: string;
  onPlacementNoteIdChange: (noteId: string) => void;
  categories: Category[];
  notes: NoteDto[];
  sourceChoice: ImportSourceChoice;
  onSourceChoiceChange: (choice: ImportSourceChoice) => void;
  keepAsReference: boolean;
  onKeepAsReferenceChange: (keepAsReference: boolean) => void;
  /** Notes Import would save now; 0 without a preview. */
  commitCount: number;
  busy: boolean;
}

export function ImportControls(props: ImportControlsProps) {
  const {
    source, importPlugins, activePlugin, onSourceChange, sourceText, sourceTextIsFromFile, onSourceTextChange, onChooseFile,
    options, onOptionChange, placementMode, onPlacementModeChange, placementCategory, onPlacementCategoryChange,
    placementNoteId, onPlacementNoteIdChange, categories, notes, sourceChoice, onSourceChoiceChange,
    keepAsReference, onKeepAsReferenceChange, commitCount, busy,
  } = props;
  const sourceTextId = useId();
  const [splitSettingsOpen, setSplitSettingsOpen] = useState(false);
  // The rest of a part-way import must land where the saved notes did, and "Keep all as reference"
  // counts only without a placement, so changing either would split one import. Locked while a
  // commit runs too: it may stop part-way, and the remainder keeps what this form says then.
  const placementLockedForRetry = sourceChoice.pendingRetry !== null;
  const placementDisabled = busy || placementLockedForRetry;

  return (
    <div className="ti-form">
      {importPlugins.length > 0 && (
        <div className="value-rows">
          <ValueSelectRow
            label="Import from"
            value={source}
            onChange={onSourceChange}
            options={[
              { value: TEXT_SOURCE, label: 'Paste or text file' },
              ...importPlugins.map((plugin) => ({
                value: plugin.id,
                label: plugin.import_extensions.length > 0
                  ? `${plugin.name} (.${plugin.import_extensions.join(', .')})`
                  : plugin.name,
              })),
            ]}
          />
        </div>
      )}

      {source === TEXT_SOURCE ? (
        <div className="ti-material">
          <div className="ti-material__head">
            <label className="ti-form__label" htmlFor={sourceTextId}>Paste text</label>
            <button type="button" className="btn btn--ghost ti-material__file" disabled={busy} onClick={onChooseFile}>
              <Icon name="folder_open" size={18} />
              Choose file
            </button>
          </div>
          <textarea
            id={sourceTextId}
            className="ti-source"
            value={sourceText}
            onChange={(event) => onSourceTextChange(event.target.value)}
            placeholder="Paste plain text, Markdown, or a tab-indented outline here."
          />
          <p className="ti-form__hint">{TEXT_FILE_FORMATS_LABEL}</p>
          <ImportRecoveryCopyLine
            sourceText={sourceText} sourceTextIsFromFile={sourceTextIsFromFile} onRestore={onSourceTextChange} disabled={busy}
          />
        </div>
      ) : (
        <p className="ti-form__hint">
          {activePlugin?.description ?? 'Choose a file to extract its text, then preview it as notes.'}
        </p>
      )}

      <ImportAttributionFields choice={sourceChoice} onChange={onSourceChoiceChange} disabled={busy} />

      <div className="value-rows">
        <ValueSelectRow
          label="Split"
          value={options.split_mode}
          options={SPLIT_MODES}
          onChange={(mode: TextImportSplitMode) => onOptionChange('split_mode', mode)}
        />
        <ValueSelectRow
          label="Placement"
          value={placementMode}
          options={PLACEMENTS}
          disabled={placementDisabled}
          onChange={onPlacementModeChange}
          descriptionId={PLACEMENT_DESCRIPTION_ID}
          description={placementLockedForRetry ? SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON : PLACEMENT_EFFECTS[placementMode]}
        />
        {placementMode === 'category' && (
          <ValueSelectRow
            label="Category"
            value={placementCategory}
            disabled={placementDisabled}
            onChange={onPlacementCategoryChange}
            describedBy={PLACEMENT_DESCRIPTION_ID}
            options={[
              { value: '', label: 'Choose category' },
              ...categories.map((category) => ({ value: category.name, label: `#${category.name}` })),
            ]}
          />
        )}
        {placementMode === 'after_note' && (
          <ValueSelectRow
            label="Previous note"
            value={placementNoteId}
            disabled={placementDisabled}
            onChange={onPlacementNoteIdChange}
            describedBy={PLACEMENT_DESCRIPTION_ID}
            options={[
              { value: '', label: 'Choose note' },
              ...notes.map((note) => ({ value: note.id, label: note.title || note.id })),
            ]}
          />
        )}
        <ImportKeepAsReferenceField
          keepAsReference={keepAsReference} onChange={onKeepAsReferenceChange} placementMode={placementMode}
          noteCount={commitCount} disabled={placementDisabled}
        />
        <DisclosureRow
          label="Split settings"
          open={splitSettingsOpen}
          onToggle={() => setSplitSettingsOpen((open) => !open)}
        >
          <ImportSplitSettings options={options} onOptionChange={onOptionChange} />
        </DisclosureRow>
      </div>
    </div>
  );
}
