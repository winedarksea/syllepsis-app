import type { Category, NoteDto, PluginDescriptor, TextImportOptions, TextImportSplitMode } from '../../types';
import { Icon } from '../../components/Icon';
import type { ImportPrimaryAction } from './importPreviewBasis';
import { ImportAsSourceFields } from './ImportAsSourceFields';
import { ImportKeepAsReferenceField } from './ImportKeepAsReferenceField';
import { SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON, type ImportSourceChoice } from './importSourceChoice';

export const TEXT_SOURCE = 'text';
/** Shown in place of the Source picker when text is the only runnable source. */
export const TEXT_ONLY_SOURCE_LABEL = 'Paste text or open a .txt or .md file';
const SOURCE_CAPTION_ID = 'ti-source-caption';
const PLACEMENT_LOCK_REASON_ID = 'ti-placement-lock-reason';

const SPLIT_MODES: { value: TextImportSplitMode; label: string }[] = [
  { value: 'smart', label: 'Smart blocks' },
  { value: 'outline', label: 'Outline (indented)' },
  { value: 'paragraph', label: 'Paragraphs' },
  { value: 'non_empty_line', label: 'Lines' },
  { value: 'one_note', label: 'One note' },
];

export type PlacementMode = 'unsorted' | 'category' | 'after_note';

interface ImportControlsProps {
  source: string;
  importPlugins: PluginDescriptor[];
  activePlugin: PluginDescriptor | null;
  onSourceChange: (source: string) => void;
  sourceText: string;
  onSourceTextChange: (text: string) => void;
  onChooseFile: () => void;
  onChoosePluginFile: () => void;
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
  busy: boolean;
  onPreview: () => void;
  commitDisabled: boolean;
  /** Which of Preview / Import is styled primary; never both. */
  primaryAction: ImportPrimaryAction;
  commitCount: number;
  onCommit: () => void;
}

export function ImportControls(props: ImportControlsProps) {
  const {
    source, importPlugins, activePlugin, onSourceChange,
    sourceText, onSourceTextChange, onChooseFile, onChoosePluginFile,
    options, onOptionChange,
    placementMode, onPlacementModeChange,
    placementCategory, onPlacementCategoryChange,
    placementNoteId, onPlacementNoteIdChange,
    categories, notes, sourceChoice, onSourceChoiceChange,
    keepAsReference, onKeepAsReferenceChange, busy, onPreview, commitDisabled, primaryAction, commitCount, onCommit,
  } = props;
  // The rest of a part-way import must land where the saved notes did, and "Keep all as reference"
  // counts only without a placement, so changing either would split one import. Locked while a
  // commit runs too: it may stop part-way, and the remainder keeps what this form says then.
  const placementLockedForRetry = sourceChoice.pendingRetry !== null;
  const placementLockReasonId = placementLockedForRetry ? PLACEMENT_LOCK_REASON_ID : undefined;
  const placementFieldProps = { disabled: busy || placementLockedForRetry, 'aria-describedby': placementLockReasonId };
  const previewButtonClass = primaryAction === 'preview' ? 'btn btn--primary' : 'btn';

  return (
    <>
      {/* A div, not a label: a label would become the accessible name of the file button inside it. */}
      <div className="ti-field">
        <span id={SOURCE_CAPTION_ID}>Source</span>
        <div className="ti-field-row">
          {importPlugins.length === 0 ? (
            <span className="ti-source-label">{TEXT_ONLY_SOURCE_LABEL}</span>
          ) : (
            <select aria-labelledby={SOURCE_CAPTION_ID} value={source} onChange={(event) => onSourceChange(event.target.value)}>
              <option value={TEXT_SOURCE}>Paste or text file</option>
              {importPlugins.map((plugin) => (
                <option key={plugin.id} value={plugin.id}>
                  {plugin.name}{plugin.import_extensions.length > 0 ? ` (.${plugin.import_extensions.join(', .')})` : ''}
                </option>
              ))}
            </select>
          )}
          {source === TEXT_SOURCE ? (
            <button className="btn" disabled={busy} onClick={onChooseFile}>
              <Icon name="folder_open" size={18} />
              <span>Choose file</span>
            </button>
          ) : (
            <button className={previewButtonClass} disabled={busy} onClick={onChoosePluginFile}>
              <Icon name="folder_open" size={18} />
              <span>Choose {activePlugin?.name ?? 'file'}</span>
            </button>
          )}
        </div>
      </div>

      {source === TEXT_SOURCE ? (
        <label className="ti-field">
          <span>Source text</span>
          <textarea
            className="ti-source"
            value={sourceText}
            onChange={(event) => onSourceTextChange(event.target.value)}
            placeholder="Paste plain text, Markdown, or a tab-indented outline here."
          />
        </label>
      ) : (
        <p className="ti-subtitle">
          {activePlugin?.description ?? 'Choose a file above to extract its text, then preview and chunk it into notes.'}
        </p>
      )}

      <ImportAsSourceFields choice={sourceChoice} onChange={onSourceChoiceChange} disabled={busy} />

      <div className="ti-controls">
        <label className="ti-field">
          <span>Split mode</span>
          <select value={options.split_mode} onChange={(event) => onOptionChange('split_mode', event.target.value as TextImportSplitMode)}>
            {SPLIT_MODES.map((mode) => (
              <option key={mode.value} value={mode.value}>{mode.label}</option>
            ))}
          </select>
        </label>

        <label className="ti-field">
          <span>Placement</span>
          <select {...placementFieldProps} value={placementMode} onChange={(event) => onPlacementModeChange(event.target.value as PlacementMode)}>
            <option value="unsorted">Not in book, or detected sections</option>
            <option value="category">Start in category</option>
            <option value="after_note">After existing note</option>
          </select>
        </label>

        {placementMode === 'category' && (
          <label className="ti-field">
            <span>Category</span>
            <select {...placementFieldProps} value={placementCategory} onChange={(event) => onPlacementCategoryChange(event.target.value)}>
              <option value="">Choose category</option>
              {categories.map((category) => (
                <option key={category.name} value={category.name}>#{category.name}</option>
              ))}
            </select>
          </label>
        )}

        {placementMode === 'after_note' && (
          <label className="ti-field">
            <span>Previous note</span>
            <select {...placementFieldProps} value={placementNoteId} onChange={(event) => onPlacementNoteIdChange(event.target.value)}>
              <option value="">Choose note</option>
              {notes.map((note) => (
                <option key={note.id} value={note.id}>{note.title || note.id}</option>
              ))}
            </select>
          </label>
        )}
      </div>
      {placementLockedForRetry && (
        <p className="ti-source-choice-hint" id={PLACEMENT_LOCK_REASON_ID}>{SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON}</p>
      )}

      <ImportKeepAsReferenceField
        keepAsReference={keepAsReference} onChange={onKeepAsReferenceChange} placementMode={placementMode}
        noteCount={commitCount} lockReasonId={placementLockReasonId} disabled={busy}
      />

      {options.split_mode === 'outline' ? (
        <div className="ti-outline-options">
          <div className="ti-controls">
            <NumberField
              label="Promote at lines"
              hint="Subtrees with at least this many lines become their own note."
              value={options.outline_promote_min_lines}
              min={2}
              onChange={(value) => onOptionChange('outline_promote_min_lines', value)}
            />
            <NumberField
              label="Promote at characters"
              hint="…or at least this many characters."
              value={options.outline_promote_min_chars}
              min={50}
              step={50}
              onChange={(value) => onOptionChange('outline_promote_min_chars', value)}
            />
            <NumberField
              label="Max promotion depth"
              hint="0 disables subtree promotion."
              value={options.outline_promote_max_depth}
              min={0}
              onChange={(value) => onOptionChange('outline_promote_max_depth', value)}
            />
            <NumberField
              label="Section min children"
              hint="Top-level lines with this many children become categories."
              value={options.outline_category_min_children}
              min={1}
              onChange={(value) => onOptionChange('outline_category_min_children', value)}
            />
          </div>
          <div className="ti-toggles">
            <Toggle
              label="Group loose top-level lines"
              checked={options.outline_group_loose_lines}
              onChange={(value) => onOptionChange('outline_group_loose_lines', value)}
            />
          </div>
        </div>
      ) : (
        <div className="ti-toggles">
          <Toggle label="Headings to sections" checked={options.detect_headings} onChange={(value) => onOptionChange('detect_headings', value)} />
          <Toggle label="Detect lists" checked={options.detect_lists} onChange={(value) => onOptionChange('detect_lists', value)} />
          <Toggle label="Detect tables" checked={options.detect_tables} onChange={(value) => onOptionChange('detect_tables', value)} />
          <Toggle label="Detect code fences" checked={options.detect_code_blocks} onChange={(value) => onOptionChange('detect_code_blocks', value)} />
          <Toggle label="Indented lines as bullets" checked={options.convert_indented_lists} onChange={(value) => onOptionChange('convert_indented_lists', value)} />
        </div>
      )}

      <div className="ti-actions">
        {source === TEXT_SOURCE ? (
          <button className={previewButtonClass} disabled={busy || !sourceText.trim()} onClick={onPreview}>
            <Icon name="visibility" size={18} />
            <span>Preview import</span>
          </button>
        ) : (
          <button className="btn" disabled={busy} onClick={onChoosePluginFile}>
            <Icon name="visibility" size={18} />
            <span>Re-run preview</span>
          </button>
        )}
        <button className={primaryAction === 'commit' ? 'btn btn--primary' : 'btn'} disabled={commitDisabled} onClick={onCommit}>
          <Icon name="upload_file" size={18} />
          <span>Import {commitCount || ''} note{commitCount === 1 ? '' : 's'}</span>
        </button>
      </div>
    </>
  );
}

function NumberField({ label, hint, value, min, step, onChange }: {
  label: string;
  hint?: string;
  value: number;
  min?: number;
  step?: number;
  onChange: (value: number) => void;
}) {
  return (
    <label className="ti-field" title={hint}>
      <span>{label}</span>
      <input
        type="number"
        value={value}
        min={min}
        step={step ?? 1}
        onChange={(event) => {
          const next = Number(event.target.value);
          if (Number.isFinite(next)) onChange(Math.max(min ?? 0, Math.floor(next)));
        }}
      />
    </label>
  );
}

export function Toggle({ label, checked, onChange }: { label: string; checked: boolean; onChange: (value: boolean) => void }) {
  return (
    <label className="ti-toggle">
      <input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />
      <span>{label}</span>
    </label>
  );
}
