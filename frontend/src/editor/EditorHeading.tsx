import { useEffect, useRef, useState, type ReactNode, type Ref } from 'react';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import type { NoteDto, NoteSyncActivity } from '../types';
import { formatRelativeTime } from '../lib/formatDate';
import { activityLabel, BodyStats, isImageObjectType } from './EditorChrome';
import './EditorHeading.css';

/** Tables, pictures and drawings fill the editor's width, so the heading follows them rather
 *  than the prose writing column. */
function noteTypeUsesWideBody(type: string) {
  return type === 'table' || isImageObjectType(type);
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
  summary: string;
  readOnly: boolean;
  summaryHidden: boolean;
  activity: NoteSyncActivity | null;
  charCount: number | null;
  onSummaryChange: (summary: string) => void;
  onCategoryClick: (category: string) => void;
  children: (detailsOpen: boolean) => ReactNode;
}

export function EditorHeading({
  compact, detailsId, detailsOpen, detailsRef, onToggleDetails,
  note, title, titleField, summary, readOnly, summaryHidden, activity, charCount,
  onSummaryChange, onCategoryClick, children,
}: Props) {
  const [summaryFocused, setSummaryFocused] = useState(false);
  const summaryRef = useRef<HTMLTextAreaElement>(null);
  // Keyed by note id so a request made on one note never reveals the field on the next.
  const [summaryRequestedForNoteId, setSummaryRequestedForNoteId] = useState<string | null>(null);
  const summaryRequested = summaryRequestedForNoteId === note.id;
  // An empty summary is tucked into Details: the heading shows it only once it has text or the
  // writer has asked for it (Add summary) and is still in the field.
  const summaryEditable = !summaryHidden && !readOnly;
  const showSummaryField = !summaryHidden
    && (summary !== '' || (summaryEditable && (summaryFocused || summaryRequested)));
  const showAddSummary = summaryEditable && detailsOpen && !showSummaryField;

  useEffect(() => {
    if (summaryRequested) summaryRef.current?.focus();
  }, [summaryRequested]);

  function sizeSummary() {
    const field = summaryRef.current;
    if (!field || document.activeElement !== field) return;
    field.style.height = 'auto';
    field.style.height = `${field.scrollHeight}px`;
  }

  return (
    <div
      className="editor-meta"
      hidden={compact && !detailsOpen}
      data-wide-body={noteTypeUsesWideBody(note.type) || undefined}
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
              setSummaryRequestedForNoteId(null);
              event.currentTarget.style.height = '';
            }}
            placeholder="One-line summary (optional)…"
          />
        )}
        {showAddSummary && (
          <button
            className="btn btn--ghost btn--sm editor-add-summary"
            type="button"
            onClick={() => setSummaryRequestedForNoteId(note.id)}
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
              onClick={() => onCategoryClick(category)}
            >
              #{category}
            </button>
          ))}
        </div>
        {children(detailsOpen)}
        {detailsOpen && compact && <BodyStats count={charCount} visible={!summaryHidden} />}
      </div>
    </div>
  );
}
