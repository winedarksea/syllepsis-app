import { useEffect, useRef, useState, type ReactNode, type Ref } from 'react';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import type { NoteDto, NoteSyncActivity } from '../types';
import { formatRelativeTime } from '../lib/formatDate';
import { useStore } from '../lib/store';
import { activityLabel, BodyStats, isImageObjectType } from './EditorChrome';
import { NoteSourceLine } from './NoteSourceLine';
import './EditorHeading.css';

/** Tables, pictures and drawings fill the editor's width, so the heading follows their edge
 *  (each kind has its own inset) rather than the prose writing column. */
function wideBodyKind(type: string): string | undefined {
  return type === 'table' || isImageObjectType(type) ? type : undefined;
}

interface Props {
  compact: boolean;
  detailsId: string;
  detailsOpen: boolean;
  detailsRef: Ref<HTMLDivElement>;
  onToggleDetails: () => void;
  note: NoteDto;
  title: string;
  titleField: ReactNode;
  /** The note's everyday fields (NotePropertyStrip), shown under the title; on phone it stays
   * visible while the rest of the heading is folded into Details. */
  propertyStrip: ReactNode;
  /** Phone with the keyboard up: the strip is one line and the source line steps aside. */
  propertyStripCollapsed?: boolean;
  summary: string;
  readOnly: boolean;
  summaryHidden: boolean;
  activity: NoteSyncActivity | null;
  charCount: number | null;
  onSummaryChange: (summary: string) => void;
  children: (detailsOpen: boolean) => ReactNode;
}

export function EditorHeading({
  compact, detailsId, detailsOpen, detailsRef, onToggleDetails,
  note, title, titleField, propertyStrip, propertyStripCollapsed = false, summary, readOnly, summaryHidden, activity, charCount,
  onSummaryChange, children,
}: Props) {
  const { setActiveCategory, setView } = useStore();
  const [summaryFocused, setSummaryFocused] = useState(false);
  const [summaryRequested, setSummaryRequested] = useState(false);
  const summaryRef = useRef<HTMLTextAreaElement>(null);
  const summaryEditable = !summaryHidden && !readOnly;
  const headingHidden = compact && !detailsOpen;
  // The field can vanish without a blur (PIN relock hides it, compact Back hides the heading,
  // another note loads), so focus/request flags are reset whenever that context changes;
  // otherwise an empty field would reappear later, untouched.
  const summaryContext = `${note.id}|${summaryEditable}|${headingHidden}`;
  const [previousSummaryContext, setPreviousSummaryContext] = useState(summaryContext);
  if (summaryContext !== previousSummaryContext) {
    setPreviousSummaryContext(summaryContext);
    setSummaryFocused(false);
    setSummaryRequested(false);
  }
  // An empty summary is tucked into Details: the heading shows it only once it has text or the
  // writer has asked for it (Add summary) and is still in the field.
  const showSummaryField = !summaryHidden
    && (summary !== '' || (summaryEditable && (summaryFocused || summaryRequested)));
  const showAddSummary = summaryEditable && detailsOpen && !showSummaryField;

  // A field hidden mid-edit keeps the height it grew to on focus; drop it with the flags above.
  useEffect(() => {
    const field = summaryRef.current;
    if (field && document.activeElement !== field) field.style.height = '';
  }, [summaryContext]);

  useEffect(() => {
    if (summaryRequested) summaryRef.current?.focus();
  }, [summaryRequested]);

  function sizeSummary() {
    const field = summaryRef.current;
    if (!field || document.activeElement !== field) return;
    field.style.height = 'auto';
    field.style.height = `${field.scrollHeight}px`;
  }

  return (<>
    {compact && (
      <div
        className="editor-meta editor-meta--property-strip"
        data-wide-body={wideBodyKind(note.type)}
        data-collapsed={propertyStripCollapsed || undefined}
      >
        {propertyStrip}
        {!propertyStripCollapsed && <NoteSourceLine note={note} />}
      </div>
    )}
    <div
      className="editor-meta"
      hidden={headingHidden}
      data-wide-body={wideBodyKind(note.type)}
    >
      {!compact && <div className="editor-title-row">
        {titleField}
        <button
          className="editor-details-toggle"
          type="button"
          aria-expanded={detailsOpen}
          aria-controls={detailsId}
          onClick={onToggleDetails}
        >
          Details
          <Icon name={detailsOpen ? 'expand_less' : 'expand_more'} size={16} />
        </button>
      </div>}
      {!compact && propertyStrip}
      {!compact && <NoteSourceLine note={note} />}
      <div
        id={detailsId}
        ref={detailsRef}
        className="editor-details"
        data-expanded={detailsOpen}
        role={compact ? 'region' : undefined}
        aria-label={compact ? 'Note details' : undefined}
        tabIndex={compact ? -1 : undefined}
      >
        {compact && <p className="editor-details-full-title">{title || 'Untitled'}</p>}
        {showSummaryField && (
          <textarea
            ref={summaryRef}
            rows={compact ? 3 : 1}
            className={`editor-summary${summaryFocused ? ' editor-summary--expanded' : ''}`}
            aria-label="Note summary"
            value={summary}
            readOnly={readOnly}
            title={summary || undefined}
            onChange={(event) => {
              onSummaryChange(event.target.value);
              if (summaryFocused) sizeSummary();
            }}
            onFocus={() => {
              setSummaryFocused(true);
              requestAnimationFrame(sizeSummary);
            }}
            onBlur={(event) => {
              setSummaryFocused(false);
              setSummaryRequested(false);
              event.currentTarget.style.height = '';
            }}
            placeholder="One-line summary (optional)…"
          />
        )}
        {showAddSummary && (
          <button
            className="btn btn--ghost btn--sm editor-add-summary"
            type="button"
            onClick={() => setSummaryRequested(true)}
          >
            <Icon name="add" size={16} />
            Add summary
          </button>
        )}
        <div className="editor-categories">
          {/* Plain notes are the default and need no label; only other types are called out. */}
          {note.type !== 'note' && <span className="editor-type-badge">{note.type}</span>}
          <HiddenByCategoryBadge note={note} />
          {activity && (
            <span className="editor-activity-chip" title={activity.detail}>
              {activityLabel(activity.kind)} {formatRelativeTime(activity.happened_at)}
            </span>
          )}
          {note.categories.map((category) => (
            <button
              key={category}
              className="editor-category-chip"
              type="button"
              onClick={() => { setActiveCategory(category); setView('category'); }}
            >
              #{category}
            </button>
          ))}
        </div>
        {children(detailsOpen)}
        {detailsOpen && compact && <BodyStats count={charCount} visible={!summaryHidden} />}
      </div>
    </div>
  </>);
}
