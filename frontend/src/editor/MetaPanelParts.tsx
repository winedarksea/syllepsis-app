// Presentational pieces for MetaPanel's accordion sections: section header, date field, and
// embedding details.

import { useState } from 'react';
import { Icon } from '../components/Icon';
import type { FlexDate, NoteEmbeddingDetails } from '../types';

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
  icon: string;
  label: string;
  isOpen: boolean;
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
  const [picking, setPicking] = useState(false);
  const hasValue = Boolean(value?.date);

  if (!hasValue && !picking) {
    return (
      <div className="meta-date">
        <span className="dp-date-label">{label}</span>
        <button className="dp-date-empty" onClick={() => setPicking(true)}>—</button>
      </div>
    );
  }

  return (
    <label className="meta-date">
      <span className="dp-date-label">{label}</span>
      <div className="dp-date-row">
        <input
          autoFocus={picking}
          type="date"
          value={flexDateValue(value)}
          onChange={(e) => onChange(makeFlexDate(e.target.value))}
          onBlur={() => { if (!value?.date) setPicking(false); }}
        />
        {hasValue && (
          <button
            className="dp-date-clear"
            onClick={() => onChange(undefined)}
            aria-label={`Clear ${label}`}
          >
            ×
          </button>
        )}
      </div>
    </label>
  );
}

export function SectionHead({ icon, label, isOpen, summary, onToggle }: SectionHeadProps) {
  return (
    <button className="dp-section-head" onClick={onToggle} aria-expanded={isOpen}>
      <Icon name={icon} size={14} className="dp-section-icon" />
      <span className="meta-label">{label}</span>
      {!isOpen && summary && <span className="dp-summary-pill">{summary}</span>}
      <Icon
        name="chevron_right"
        size={14}
        className={`dp-section-chevron${isOpen ? ' dp-section-chevron--open' : ''}`}
      />
    </button>
  );
}
