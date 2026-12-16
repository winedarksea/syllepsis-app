// Presentational pieces for MetaPanel's accordion sections: section header, date field, and
// embedding details.

import { useId } from 'react';
import { Icon } from '../components/Icon';
import type { FlexDate, NoteEmbeddingDetails } from '../types';

const SECTION_CHEVRON_ICON_SIZE = 18;

function flexDateValue(d?: FlexDate): string {
  return d?.date ? d.date.slice(0, 10) : '';
}

function makeFlexDate(value: string): FlexDate | undefined {
  return value ? { date: value } : undefined;
}

function VectorPreview({ label, vector }: { label: string; vector: number[] | null }) {
  if (!vector) return <div>{label}: none</div>;
  return (
    <details className="editor-vector-preview">
      <summary>{label}: {vector.length} values</summary>
      <code>{vector.map((value) => Number(value).toFixed(4)).join(', ')}</code>
    </details>
  );
}

export function AdvancedContent({ embeddingDetails }: { embeddingDetails: NoteEmbeddingDetails | null }) {
  if (!embeddingDetails) return <div className="editor-advanced-empty">Embedding details unavailable.</div>;
  return (
    <div className="editor-embedding-details">
      <div>Status: {embeddingDetails.status}</div>
      <div>Model: {embeddingDetails.model_id ?? 'unknown'}</div>
      <div>Dimensions: {embeddingDetails.dimensions ?? 'unknown'}</div>
      <VectorPreview label="Summary vector" vector={embeddingDetails.summary_vector ?? null} />
      <VectorPreview label="Body vector" vector={embeddingDetails.full_note_vector ?? null} />
      {/* Only Picture and Drawing notes have an image; other notes leave image_status unset. */}
      {embeddingDetails.image_status != null && (
        <>
          <div>Image: {embeddingDetails.image_status}</div>
          <VectorPreview label="Image vector" vector={embeddingDetails.image_vector ?? null} />
        </>
      )}
    </div>
  );
}

interface SectionHeadProps {
  label: string;
  isOpen: boolean;
  /** The section's current value, readable while it is closed ("None", "Due Dec 16"). */
  summary?: string;
  onToggle: () => void;
}

export function DateField({
  label,
  value,
  onChange,
}: {
  label: string;
  value?: FlexDate;
  onChange: (d: FlexDate | undefined) => void;
}) {
  const inputId = useId();
  const hasValue = Boolean(value?.date);

  return (
    <div className="meta-date">
      <label htmlFor={inputId} className="dp-date-label">{label}</label>
      <div className="dp-date-row">
        <input
          id={inputId}
          type="date"
          value={flexDateValue(value)}
          onChange={(e) => onChange(makeFlexDate(e.target.value))}
        />
        {hasValue && (
          <button
            type="button"
            className="btn btn--ghost btn--sm dp-date-clear"
            onClick={() => onChange(undefined)}
            aria-label={`Clear ${label}`}
          >
            Clear
          </button>
        )}
      </div>
    </div>
  );
}

export function SectionHead({ label, isOpen, summary, onToggle }: SectionHeadProps) {
  return (
    <button type="button" className="dp-section-head" onClick={onToggle} aria-expanded={isOpen}>
      {/* The space keeps label and value apart in the button's accessible name. */}
      <span className="dp-section-label">{label}</span>{' '}
      {!isOpen && summary && <span className="dp-section-value">{summary}</span>}
      <Icon
        name="chevron_right"
        size={SECTION_CHEVRON_ICON_SIZE}
        className={`dp-section-chevron${isOpen ? ' dp-section-chevron--open' : ''}`}
      />
    </button>
  );
}
