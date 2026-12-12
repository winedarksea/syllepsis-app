// Collapsible metadata editor for a note: accordion sections with icon headers,
// chip-based workflow controls, 2×2 dates grid, and privacy toggle chips.
// Field edits are applied to a NoteDto copy via `onChange`; the parent editor persists them
// through the normal updateNote save path. Lock and PIN changes are persisted by the server
// right away and come back through `onPersistedChange`; the book position changes only through
// the Place in book dialog, which applies its result through `placementEditorSession`.

import { useEffect, useMemo, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { humanize } from '../lib/utils';
import { Icon } from '../components/Icon';
import { WorldLocationHelper } from '../components/WorldLocationHelper';
import { LockModeControl } from './LockModeControl';
import { MetaPrivacySection } from './MetaPrivacySection';
import { MetaPositionSection } from './MetaPositionSection';
import { CategoryCombobox } from '../components/CategoryCombobox';
import type { PlacementEditorSession, PlacementSequenceControl } from '../placement';
import { NOTEBOX_CLASSIFICATIONS } from '../views/noteboxOptions';
import { AdvancedContent, DateField, SectionHead } from './MetaPanelParts';
import {
  CLASSIFICATION_KINDS, NOTE_STATUSES, PRIORITIES, formatDateShort, formatTimestamp,
  localDateString,
} from './metaPanelOptions';
import type {
  NoteDto, Category, ClassificationKind, NoteStatus, NoteEmbeddingDetails, NoteTitleEntry,
} from '../types';

interface Props {
  embeddedOpen?: boolean;
  note: NoteDto;
  categories: Category[];
  /** Every note's title, empty until `requestNoteTitles` has loaded it. */
  noteTitles: NoteTitleEntry[];
  requestNoteTitles: () => void;
  onChange: (next: NoteDto) => void;
  /** A note the server already saved (lock/PIN change): shown without marking the editor dirty. */
  onPersistedChange: (persisted: NoteDto) => void;
  /** The editor's side of a placement: save first, hold autosave, adopt the placed note. */
  placementEditorSession: PlacementEditorSession;
  /** Set while the note was opened from a list (triage loop): offers "Place and next". */
  placementSequence?: PlacementSequenceControl;
  /** The title as typed in the editor, for the Place in book dialog heading. */
  liveTitle: string;
  /** Saves the editor's unsaved text; resolves false (and the change is not made) if that fails. */
  saveBeforeLockChange: () => Promise<boolean>;
}

export function MetaPanel({
  note, categories, noteTitles, requestNoteTitles, onChange, onPersistedChange, placementEditorSession,
  placementSequence, liveTitle, saveBeforeLockChange, embeddedOpen,
}: Props) {
  const { setActiveCategory, setView } = useStore();
  const [open, setOpen] = useState(false);
  const [openSections, setOpenSections] = useState<Set<string>>(() => new Set());
  const [embeddingDetails, setEmbeddingDetails] = useState<NoteEmbeddingDetails | null>(null);
  const advancedSectionOpen = (embeddedOpen ?? open) && openSections.has('advanced');

  // Embedding details are only shown in the Advanced section, so they are read when it opens
  // rather than on every note open.
  useEffect(() => {
    if (!advancedSectionOpen) return;
    let cancelled = false;
    api.noteEmbeddingDetails(note.id)
      .then((details) => { if (!cancelled) setEmbeddingDetails(details); })
      .catch(() => { if (!cancelled) setEmbeddingDetails(null); });
    return () => { cancelled = true; };
  }, [advancedSectionOpen, note.id]);

  const categoryNames = useMemo(() => categories.map((category) => category.name), [categories]);
  // The position summary ("after <title>") is the panel's only user of the title list.
  const positionSectionOpen = (embeddedOpen ?? open) && openSections.has('position');
  useEffect(() => {
    if (positionSectionOpen) requestNoteTitles();
  }, [positionSectionOpen, requestNoteTitles]);

  const patch = (partial: Partial<NoteDto>) => onChange({ ...note, ...partial });
  const patchMeta = (partial: Partial<NoteDto['metadata']>) =>
    onChange({ ...note, metadata: { ...note.metadata, ...partial } });
  const patchWorkflowStatus = (status: NoteStatus | undefined) => {
    const today = localDateString();
    const dates = { ...note.metadata.dates };
    if (status === 'active' && !dates.started) dates.started = { date: today };
    if (status === 'done' && !dates.completed) dates.completed = { date: today };
    patchMeta({ status, dates });
  };

  const toggleSection = (id: string) => {
    setOpenSections((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id); else next.add(id);
      return next;
    });
  };

  // The combobox has already normalised and de-duplicated the name; a new one is only ever an
  // explicit "Create" choice. Saved with the note like any other field edit.
  const addCategory = (name: string) => {
    if (!note.categories.includes(name)) patch({ categories: [...note.categories, name] });
  };
  const removeCategory = (name: string) =>
    patch({ categories: note.categories.filter((c) => c !== name) });

  // Summary pills
  const catSummary = note.categories.length
    ? `${note.categories.length} ${note.categories.length === 1 ? 'category' : 'categories'}`
    : undefined;
  const primaryTaskDate = note.metadata.dates.due ?? note.metadata.dates.scheduled;
  const isTodo = note.metadata.classification.kind === 'todo';
  const dateSummary = primaryTaskDate
    ? `${note.metadata.dates.due ? 'Due' : 'Scheduled'} ${formatDateShort(primaryTaskDate.date)}`
    : undefined;
  const statusSummary = note.metadata.status ? humanize(note.metadata.status) : undefined;

  return (
    <div className="meta-panel" hidden={embeddedOpen === false}>
      {embeddedOpen === undefined && (
        <button className="meta-panel-toggle" aria-expanded={open} onClick={() => setOpen((v) => !v)}>
          <Icon name={open ? 'expand_more' : 'chevron_right'} size={14} />
          {' '}Details &amp; metadata
        </button>
      )}

      {(embeddedOpen ?? open) && (
        <div className="meta-panel-body">

          {/* Workflow: status, priority, modifiers */}
          <section className="meta-section">
            <SectionHead
              icon="tune"
              label="Workflow"
              isOpen={openSections.has('workflow')}
              summary={statusSummary}
              onToggle={() => toggleSection('workflow')}
            />
            {openSections.has('workflow') && (
              <div className="dp-section-body">
                <div className="meta-row">
                  <button
                    className="dp-status-chip"
                    aria-pressed={!note.metadata.status}
                    onClick={() => patchWorkflowStatus(undefined)}
                  >
                    No status
                  </button>
                  {NOTE_STATUSES.map((s) => (
                    <button
                      key={s}
                      className="dp-status-chip"
                      aria-pressed={note.metadata.status === s}
                      onClick={() => patchWorkflowStatus(note.metadata.status === s ? undefined : s)}
                    >
                      {humanize(s)}
                    </button>
                  ))}
                </div>

                <div className="segmented dp-priority-group">
                  {PRIORITIES.map((p) => (
                    <button
                      key={p}
                      className="segmented__item dp-priority-btn"
                      aria-pressed={note.metadata.classification.priority === p}
                      onClick={() => patchMeta({
                        classification: { ...note.metadata.classification, priority: p },
                      })}
                    >
                      {humanize(p)}
                    </button>
                  ))}
                </div>

                <div className="meta-row">
                  <button
                    className={`dp-modifier-chip${note.metadata.classification.starred ? ' dp-modifier-chip--active' : ''}`}
                    onClick={() => patchMeta({
                      classification: { ...note.metadata.classification, starred: !note.metadata.classification.starred },
                    })}
                    title="Starred"
                  >
                    <Icon name="star" size={14} fill={note.metadata.classification.starred} />
                    Starred
                  </button>
                  {!['picture', 'drawing'].includes(note.type) && (
                    <button
                      className={`dp-modifier-chip${note.metadata.lifecycle?.archived ? ' dp-modifier-chip--active' : ''}`}
                      onClick={() => patchMeta({
                        lifecycle: { ...note.metadata.lifecycle, archived: !note.metadata.lifecycle?.archived },
                      })}
                    >
                      Archived
                    </button>
                  )}
                  <LockModeControl
                    note={note}
                    onPersistedChange={onPersistedChange}
                    saveBeforeLockChange={saveBeforeLockChange}
                  />
                </div>

                {isTodo && (
                  <p className="meta-hint">
                    Use <code>waiting:note-id</code> or <code>blocked-by:note-id</code> in the body to link tasks.
                    The note id is the <code>id:</code> field from the note's frontmatter.
                  </p>
                )}
              </div>
            )}
          </section>

          {/* Categories */}
          <section className="meta-section">
            <SectionHead
              icon="tag"
              label="Categories"
              isOpen={openSections.has('categories')}
              summary={catSummary}
              onToggle={() => toggleSection('categories')}
            />
            {openSections.has('categories') && (
              <div className="dp-section-body">
                <div className="meta-chips">
                  {note.categories.map((c) => (
                    <span key={c} className="meta-chip">
                      <button
                        className="meta-chip-link"
                        onClick={() => { setActiveCategory(c); setView('category'); }}
                      >
                        #{c}
                      </button>
                      <button className="meta-chip-x" onClick={() => removeCategory(c)} aria-label={`Remove ${c}`}>×</button>
                    </span>
                  ))}
                  <CategoryCombobox
                    className="meta-chip-input"
                    categories={categoryNames}
                    excluded={note.categories}
                    onChoose={addCategory}
                    placeholder="Add category…"
                    ariaLabel="Add category"
                  />
                </div>
              </div>
            )}
          </section>

          {/* Dates */}
          <section className="meta-section">
            <SectionHead
              icon="calendar_today"
              label={isTodo ? 'Task dates' : 'Dates'}
              isOpen={openSections.has('dates')}
              summary={dateSummary}
              onToggle={() => toggleSection('dates')}
            />
            {openSections.has('dates') && (
              <div className="dp-section-body">
                <div className="dp-task-dates-grid">
                  <DateField
                    label="Scheduled"
                    value={note.metadata.dates.scheduled}
                    onChange={(d) => patchMeta({ dates: { ...note.metadata.dates, scheduled: d } })}
                  />
                  <DateField
                    label="Started"
                    value={note.metadata.dates.started}
                    onChange={(d) => patchMeta({ dates: { ...note.metadata.dates, started: d } })}
                  />
                  <DateField
                    label="Due"
                    value={note.metadata.dates.due}
                    onChange={(d) => patchMeta({ dates: { ...note.metadata.dates, due: d } })}
                  />
                  <DateField
                    label="Completed"
                    value={note.metadata.dates.completed}
                    onChange={(d) => patchMeta({ dates: { ...note.metadata.dates, completed: d } })}
                  />
                </div>
                <div className="dp-system-dates-row">
                  <div className="meta-date-readonly">
                    Created
                    <span>{formatTimestamp(note.metadata.dates.created)}</span>
                  </div>
                  <div className="meta-date-readonly">
                    Updated
                    <span>{formatTimestamp(note.metadata.dates.updated)}</span>
                  </div>
                </div>
              </div>
            )}
          </section>

          {/* Location */}
          <section className="meta-section">
            <SectionHead
              icon="place"
              label="Location"
              isOpen={openSections.has('location')}
              onToggle={() => toggleSection('location')}
            />
            {openSections.has('location') && (
              <div className="dp-section-body">
                <input
                  className="meta-input"
                  value={note.location ?? ''}
                  onChange={(e) => patch({ location: e.target.value || undefined })}
                  placeholder='e.g. "Tokyo", "48.85,2.35", or "earth/48.85,2.35"'
                />
                <WorldLocationHelper onApply={(token) => patch({ location: token })} />
              </div>
            )}
          </section>

          <MetaPositionSection
            note={note}
            categories={categories}
            noteTitles={noteTitles}
            isOpen={openSections.has('position')}
            onToggle={() => toggleSection('position')}
            editorSession={placementEditorSession}
            placementSequence={placementSequence}
            liveTitle={liveTitle}
          />

          {/* Classification */}
          <section className="meta-section">
            <SectionHead
              icon="label"
              label="Classification"
              isOpen={openSections.has('classification')}
              summary={NOTEBOX_CLASSIFICATIONS[note.metadata.classification.kind]}
              onToggle={() => toggleSection('classification')}
            />
            {openSections.has('classification') && (
              <div className="dp-section-body">
                <div className="meta-row">
                  <select
                    value={note.metadata.classification.kind}
                    onChange={(e) => patchMeta({
                      classification: { ...note.metadata.classification, kind: e.target.value as ClassificationKind },
                    })}
                  >
                    {CLASSIFICATION_KINDS.map((s) => <option key={s} value={s}>{NOTEBOX_CLASSIFICATIONS[s]}</option>)}
                  </select>
                </div>
              </div>
            )}
          </section>

          <MetaPrivacySection
            note={note}
            isOpen={openSections.has('privacy')}
            onToggle={() => toggleSection('privacy')}
            patchMeta={patchMeta}
            onPersistedChange={onPersistedChange}
            saveBeforeLockChange={saveBeforeLockChange}
          />

          {/* Advanced: embedding details */}
          <section className="meta-section">
            <SectionHead
              icon="memory"
              label="Advanced"
              isOpen={openSections.has('advanced')}
              onToggle={() => toggleSection('advanced')}
            />
            {openSections.has('advanced') && (
              <div className="dp-section-body editor-advanced-meta">
                <AdvancedContent embeddingDetails={embeddingDetails} />
              </div>
            )}
          </section>

        </div>
      )}
    </div>
  );
}
