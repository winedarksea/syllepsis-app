// Collapsible metadata editor for a note's rarer fields: accordion sections that state their value
// while closed. Each kind of choice has its own control: segments for priority, a switch row per
// independent state, a named dropdown for the editing lock, and privacy effects spelled out. Status, classification and book
// position live in the property strip under the title (NotePropertyStrip).
// Field edits are applied to a NoteDto copy via `onChange`; the parent editor persists them
// through the normal updateNote save path. Lock and PIN changes are persisted by the server
// right away and come back through `onPersistedChange`.

import { useEffect, useMemo, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { humanize } from '../lib/utils';
import { Icon } from '../components/Icon';
import { SegmentedChoice } from '../components/SegmentedChoice';
import { SwitchRow } from '../components/SwitchRow';
import { WorldLocationHelper } from '../components/WorldLocationHelper';
import { LockModeControl } from './LockModeControl';
import { MetaPrivacySection } from './MetaPrivacySection';
import { CategoryCombobox } from '../components/CategoryCombobox';
import { AdvancedContent, DateField, SectionHead } from './MetaPanelParts';
import { EDITING_LOCK_LABELS, PRIORITIES, formatDateShort, formatTimestamp } from './metaPanelOptions';
import type { NoteDto, Category, NoteEmbeddingDetails } from '../types';
import './MetaPanel.css';

const ADD_CATEGORY_ICON_SIZE = 16;
const NO_VALUE_LABEL = 'None';
/** Filing a note is what Details is opened for most, so its row is in view at once. */
const SECTIONS_OPEN_AT_FIRST = ['categories'];
const PRIORITY_OPTIONS = PRIORITIES.map((priority) => ({ value: priority, label: humanize(priority) }));

function categoriesValue(note: NoteDto): string {
  return note.categories.length > 0 ? note.categories.map((category) => `#${category}`).join(' ') : NO_VALUE_LABEL;
}

/** "Important · Starred · Fact-check gate": the priority, then whatever else is set. */
function workflowValue(note: NoteDto): string {
  const { classification, lifecycle } = note.metadata;
  const lock = lifecycle?.lock ?? 'none';
  return [
    humanize(classification.priority),
    classification.starred ? 'Starred' : null,
    lifecycle?.archived ? 'Archived' : null,
    lock !== 'none' ? EDITING_LOCK_LABELS[lock] : null,
  ].filter(Boolean).join(' · ');
}

interface Props {
  embeddedOpen?: boolean;
  note: NoteDto;
  categories: Category[];
  onChange: (next: NoteDto) => void;
  /** A note the server already saved (lock/PIN change): shown without marking the editor dirty. */
  onPersistedChange: (persisted: NoteDto) => void;
  /** Saves the editor's unsaved text; resolves false (and the change is not made) if that fails. */
  saveBeforeLockChange: () => Promise<boolean>;
}

export function MetaPanel({
  note, categories, onChange, onPersistedChange, saveBeforeLockChange, embeddedOpen,
}: Props) {
  const { setActiveCategory, setView } = useStore();
  const [open, setOpen] = useState(false);
  const [openSections, setOpenSections] = useState<Set<string>>(() => new Set(SECTIONS_OPEN_AT_FIRST));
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

  const patch = (partial: Partial<NoteDto>) => onChange({ ...note, ...partial });
  const patchMeta = (partial: Partial<NoteDto['metadata']>) =>
    onChange({ ...note, metadata: { ...note.metadata, ...partial } });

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

  const primaryTaskDate = note.metadata.dates.due ?? note.metadata.dates.scheduled;
  const isTodo = note.metadata.classification.kind === 'todo';
  const dateSummary = primaryTaskDate
    ? `${note.metadata.dates.due ? 'Due' : 'Scheduled'} ${formatDateShort(primaryTaskDate.date)}`
    : undefined;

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

          <section className="meta-section">
            <SectionHead
              label="Categories"
              isOpen={openSections.has('categories')}
              summary={categoriesValue(note)}
              onToggle={() => toggleSection('categories')}
            />
            {openSections.has('categories') && (
              <div className="dp-section-body">
                {note.categories.length > 0 && (
                  <div className="meta-chips">
                    {note.categories.map((c) => (
                      <span key={c} className="meta-chip">
                        <button
                          type="button"
                          className="meta-chip-link"
                          onClick={() => { setActiveCategory(c); setView('category'); }}
                        >
                          #{c}
                        </button>
                        <button type="button" className="meta-chip-x" onClick={() => removeCategory(c)} aria-label={`Remove ${c}`}>×</button>
                      </span>
                    ))}
                  </div>
                )}
                <div className="dp-add-category">
                  <Icon name="add" size={ADD_CATEGORY_ICON_SIZE} />
                  <CategoryCombobox
                    className="dp-add-category__input"
                    categories={categoryNames}
                    excluded={note.categories}
                    onChoose={addCategory}
                    placeholder="Add category"
                    ariaLabel="Add category"
                  />
                </div>
              </div>
            )}
          </section>

          {/* Workflow: priority and modifiers (status is in the property strip) */}
          <section className="meta-section">
            <SectionHead
              label="Workflow"
              isOpen={openSections.has('workflow')}
              summary={workflowValue(note)}
              onToggle={() => toggleSection('workflow')}
            />
            {openSections.has('workflow') && (
              <div className="dp-section-body">
                <SegmentedChoice
                  label="Priority"
                  options={PRIORITY_OPTIONS}
                  value={note.metadata.classification.priority}
                  onChange={(priority) => patchMeta({
                    classification: { ...note.metadata.classification, priority },
                  })}
                />
                <div className="dp-rows">
                  <SwitchRow
                    label="Starred"
                    checked={note.metadata.classification.starred}
                    onChange={(starred) => patchMeta({
                      classification: { ...note.metadata.classification, starred },
                    })}
                  />
                  {!['picture', 'drawing'].includes(note.type) && (
                    <SwitchRow
                      label="Archived"
                      checked={Boolean(note.metadata.lifecycle?.archived)}
                      onChange={(archived) => patchMeta({ lifecycle: { ...note.metadata.lifecycle, archived } })}
                    />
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

          {/* Dates */}
          <section className="meta-section">
            <SectionHead
              label={isTodo ? 'Task dates' : 'Dates'}
              isOpen={openSections.has('dates')}
              summary={dateSummary ?? NO_VALUE_LABEL}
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
              label="Location"
              isOpen={openSections.has('location')}
              summary={note.location || NO_VALUE_LABEL}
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
