// "Import as source" on the Import page: the notes become excerpts of someone else's document,
// each carrying the source's title, kind and its own pages. Title and kind are filled in from the
// picked file; the writer can change them before importing.

import { useId } from 'react';
import { SOURCE_KIND_LABELS, sourceKindLabel } from '../../lib/noteSource';
import { MISSING_SOURCE_TITLE_REASON, SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON, type ImportSourceChoice } from './importSourceChoice';
import './ImportAsSourceFields.css';

interface ImportAsSourceFieldsProps {
  choice: ImportSourceChoice;
  onChange: (choice: ImportSourceChoice) => void;
  /** Locked while a preview or commit runs: the commit reads the choice it started with. */
  disabled: boolean;
}

export function ImportAsSourceFields({ choice, onChange, disabled }: ImportAsSourceFieldsProps) {
  const fieldIdPrefix = useId();
  const kindIsListed = Object.hasOwn(SOURCE_KIND_LABELS, choice.kind);
  const titleMissing = choice.importAsSource && !choice.title.trim();
  const lockedForRetry = choice.pendingRetry !== null;
  return (
    <fieldset className="ti-source-choice" disabled={disabled || lockedForRetry}>
      <label className="ti-toggle">
        <input
          type="checkbox"
          checked={choice.importAsSource}
          onChange={(event) => onChange({ ...choice, importAsSource: event.target.checked })}
        />
        <span>Import as source</span>
      </label>
      <p className="ti-source-choice-hint">
        For someone else&apos;s writing, such as a paper or a PDF. Each note keeps the source and its pages,
        and stays apart from your own notes.
      </p>
      {lockedForRetry && <p className="ti-source-choice-hint">{SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON}</p>}
      {choice.importAsSource && (
        <div className="ti-controls ti-source-choice-fields">
          <label className="ti-field" htmlFor={`${fieldIdPrefix}-title`}>
            <span>Source title</span>
            <input
              id={`${fieldIdPrefix}-title`}
              type="text"
              value={choice.title}
              placeholder="e.g. Chen et al. 2024"
              aria-invalid={titleMissing}
              aria-describedby={titleMissing ? `${fieldIdPrefix}-title-missing` : undefined}
              onChange={(event) => onChange({ ...choice, title: event.target.value })}
            />
          </label>
          <label className="ti-field" htmlFor={`${fieldIdPrefix}-kind`}>
            <span>Kind</span>
            <select
              id={`${fieldIdPrefix}-kind`}
              value={choice.kind}
              onChange={(event) => onChange({ ...choice, kind: event.target.value })}
            >
              {Object.entries(SOURCE_KIND_LABELS).map(([kind, label]) => (
                <option key={kind} value={kind}>{label}</option>
              ))}
              {/* A kind written by a plugin or a newer build stays selectable as it is. */}
              {!kindIsListed && <option value={choice.kind}>{sourceKindLabel(choice.kind)}</option>}
            </select>
          </label>
          {titleMissing && (
            <p className="ti-source-choice-missing" id={`${fieldIdPrefix}-title-missing`}>{MISSING_SOURCE_TITLE_REASON}</p>
          )}
        </div>
      )}
    </fieldset>
  );
}
