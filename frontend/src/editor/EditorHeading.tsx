import { useId, useRef, useState, type ReactNode } from 'react';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import type { NoteDto, NoteSyncActivity } from '../types';
import { activityLabel, BodyStats, formatRelativeTime } from './EditorChrome';
import './EditorHeading.css';

interface Props {
  compact: boolean;
  note: NoteDto;
  title: string;
  summary: string;
  readOnly: boolean;
  summaryHidden: boolean;
  activity: NoteSyncActivity | null;
  charCount: number | null;
  onTitleChange: (title: string) => void;
  onSummaryChange: (summary: string) => void;
  onCategoryClick: (category: string) => void;
  children: (detailsOpen: boolean) => ReactNode;
}

export function EditorHeading({
  compact, note, title, summary, readOnly, summaryHidden, activity, charCount,
  onTitleChange, onSummaryChange, onCategoryClick, children,
}: Props) {
  const detailsId = useId();
  const [detailsOpen, setDetailsOpen] = useState(false);
  const [summaryFocused, setSummaryFocused] = useState(false);
  const summaryRef = useRef<HTMLTextAreaElement>(null);

  function sizeSummary() {
    const field = summaryRef.current;
    if (!field || document.activeElement !== field) return;
    field.style.height = 'auto';
    field.style.height = `${field.scrollHeight}px`;
  }

  return (
    <div className="editor-meta">
      <div className="editor-title-row">
        <input
          className="editor-title"
          aria-label="Note title"
          value={title}
          readOnly={readOnly}
          onChange={(event) => onTitleChange(event.target.value)}
          placeholder="Note title…"
        />
        <button
          className="editor-details-toggle"
          type="button"
          aria-expanded={detailsOpen}
          aria-controls={detailsId}
          onClick={() => setDetailsOpen((open) => !open)}
        >
          Details
          <Icon name={detailsOpen ? 'expand_less' : 'expand_more'} size={16} />
        </button>
      </div>
      <div
        id={detailsId}
        className="editor-details"
        data-expanded={detailsOpen}
        hidden={compact && !detailsOpen}
      >
        {(!summaryHidden && (!readOnly || summary)) && (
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
              event.currentTarget.style.height = '';
            }}
            placeholder="One-line summary (optional)…"
          />
        )}
        <div className="editor-categories">
          <span className="editor-type-badge">{note.type}</span>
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
