import { useEffect, useRef, useState, type ReactNode, type Ref } from 'react';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import type { NoteDto, NoteSyncActivity } from '../types';
import { formatRelativeTime } from '../lib/formatDate';
import { shownNoteSourceOf } from '../lib/noteSource';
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
  /** The editable title; null on phones in Read, where the header's first row holds it and
   *  Details shows the full text instead. */
  titleField: ReactNode | null;
  /** The note's everyday fields (NotePropertyStrip): under the title on wide screens; on phones
   * the top of Details, which the header's action row opens. */
  propertyStrip: ReactNode;
  /** A new note's removable categories (NewNoteCategoryLine), shown under the title instead of the
   *  plain chips; null for every other note. */
  newNoteCategoryLine?: ReactNode;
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
  note, title, titleField, propertyStrip, newNoteCategoryLine = null, summary, readOnly, summaryHidden, activity, charCount,
  onSummaryChange, children,
}: Props) {
  const { setActiveCategory, setView } = useStore();
  const [summaryFocused, setSummaryFocused] = useState(false);
  const [summaryRequested, setSummaryRequested] = useState(false);
  const summaryRef = useRef<HTMLTextAreaElement>(null);
  const summaryEditable = !summaryHidden && !readOnly;
  const compactTitleInHeading = compact && titleField !== null;
  const compactDetailsHidden = compact && !detailsOpen;
  // A phone heading is otherwise all Details; it stays up while editing to hold the title, and on an
  // imported excerpt to say whose words these are.
  const headingHidden = compactDetailsHidden && !compactTitleInHeading && !shownNoteSourceOf(note);
  // The field can vanish without a blur (PIN relock hides it, compact Back hides Details,
  // another note loads), so focus/request flags are reset whenever that context changes;
  // otherwise an empty field would reappear later, untouched.
  const summaryContext = `${note.id}|${summaryEditable}|${compactDetailsHidden}`;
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
      {compactTitleInHeading && titleField}
      {newNoteCategoryLine}
      {!compact && propertyStrip}
      <NoteSourceLine note={note} />
      <div
        id={detailsId}
        ref={detailsRef}
        className="editor-details"
        hidden={compactDetailsHidden}
        data-expanded={detailsOpen}
        role={compact ? 'region' : undefined}
        aria-label={compact ? 'Note details' : undefined}
        tabIndex={compact ? -1 : undefined}
      >
        {compact && <>
          {!compactTitleInHeading && <p className="editor-details-full-title">{title || 'Untitled'}</p>}
          {propertyStrip}
        </>}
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
          {!newNoteCategoryLine && <HiddenByCategoryBadge note={note} />}
          {activity && (
            <span className="editor-activity-chip" title={activity.detail}>
              {activityLabel(activity.kind)} {formatRelativeTime(activity.happened_at)}
            </span>
          )}
          {/* Open Details has the same categories, editable, right below. */}
          {!newNoteCategoryLine && !detailsOpen && note.categories.map((category) => (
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
