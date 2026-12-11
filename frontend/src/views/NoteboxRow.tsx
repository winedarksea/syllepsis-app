import { useId } from 'react';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import { NoteBadge } from '../components/NoteBadge';
import { displayTitle, humanize } from '../lib/utils';
import type { NoteDto, NoteboxBadge, NoteboxBadgesConfig, TimelineDateField } from '../types';
import type { PlacementSuggestions } from '../types/placement';
import { NOTEBOX_CLASSIFICATIONS, NOTEBOX_SORT_FIELDS, noteDateValue } from './noteboxOptions';
import { PlacementSuggestionLine } from './PlacementSuggestionLine';

const localDateFormatter = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' });
const calendarDateFormatter = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeZone: 'UTC' });

interface NoteboxRowProps {
  note: NoteDto;
  sortField: TimelineDateField;
  suggestion?: PlacementSuggestions;
  /** Undefined until fetched (or while badges are off). */
  badges?: readonly NoteboxBadge[];
  badgeThresholds?: NoteboxBadgesConfig | null;
  onOpen: (noteId: string) => void;
  onSuggestionAccepted: (note: NoteDto, notices: string[]) => void;
}

export function NoteboxRow({
  note, sortField, suggestion, badges, badgeThresholds, onOpen, onSuggestionAccepted,
}: NoteboxRowProps) {
  const rowId = useId();
  const classification = note.metadata.classification;
  const archived = note.metadata.lifecycle?.archived;
  const privateNote = note.metadata.lifecycle?.hidden;
  const hasStatus = archived || privateNote || note.pin_locked || Boolean(note.hidden_by_categories?.length);

  const title = note.pin_locked ? displayTitle(note.title) : displayTitle(note.title, note.summary, note.body);
  const preview = note.pin_locked
    ? undefined
    : [note.summary, note.body].map((value) => value.trim()).find((value) => value && value !== title);
  const metadata = [
    classification.kind === 'note' ? null : NOTEBOX_CLASSIFICATIONS[classification.kind],
    note.type === 'note' ? null : humanize(note.type),
    ...note.categories.map((category) => `#${category}`),
  ].filter(Boolean).join(' · ');
  const date = noteDateValue(note, sortField);
  const dateTimestamp = date ? Date.parse(date) : NaN;
  // Calendar dates are stored without a time zone. Formatting their timestamp in UTC keeps the day intact.
  const dateFormatter = date?.length === 10 ? calendarDateFormatter : localDateFormatter;
  const dateLabel = Number.isFinite(dateTimestamp)
    ? `${NOTEBOX_SORT_FIELDS[sortField]} ${dateFormatter.format(dateTimestamp)}`
    : null;
  const shownBadges = badgeThresholds && badges?.length ? badges : [];
  const descriptionIds = [
    dateLabel && `${rowId}-date`,
    classification.starred && `${rowId}-starred`,
    shownBadges.length > 0 && `${rowId}-badges`,
    hasStatus && `${rowId}-status`,
    preview && `${rowId}-preview`,
    metadata && `${rowId}-metadata`,
  ].filter(Boolean).join(' ');

  return (
    <li className="list-row uq-row">
      <button
        type="button"
        className="list-row__body uq-card selectable"
        onClick={() => onOpen(note.id)}
        aria-labelledby={`${rowId}-title`}
        aria-describedby={descriptionIds || undefined}
      >
        <span className="uq-row-heading">
          <span className="uq-row-label">
            <span className="list-row__title uq-row-title" id={`${rowId}-title`}>{title}</span>
            {classification.starred && (
              <span className="uq-row-star" id={`${rowId}-starred`}>
                <Icon name="star" size={16} fill title="Starred" />
              </span>
            )}
            {badgeThresholds && shownBadges.length > 0 && (
              <span className="uq-row-badges" id={`${rowId}-badges`}>
                {shownBadges.map((badge) => <NoteBadge key={badge} badge={badge} thresholds={badgeThresholds} />)}
              </span>
            )}
          </span>
          {dateLabel && <time className="list-row__meta uq-row-date" dateTime={date} id={`${rowId}-date`}>{dateLabel}</time>}
        </span>
        {hasStatus && (
          <span className="list-row__meta uq-row-status" id={`${rowId}-status`}>
            {archived && <span>Archived</span>}
            {privateNote && <span>Private</span>}
            <HiddenByCategoryBadge note={note} />
            {note.pin_locked && (
              <span className="uq-row-locked">
                <Icon name="lock" size={14} />
                <span>Locked</span>
                <span aria-hidden="true">·</span>
                <span>Enter PIN to view</span>
              </span>
            )}
          </span>
        )}
        {preview && <span className="list-row__preview" id={`${rowId}-preview`}>{preview}</span>}
        {metadata && <span className="list-row__meta uq-row-metadata" id={`${rowId}-metadata`}>{metadata}</span>}
      </button>
      {suggestion && !note.sorted && (
        <PlacementSuggestionLine noteId={note.id} suggestion={suggestion} onAccepted={onSuggestionAccepted} />
      )}
    </li>
  );
}
