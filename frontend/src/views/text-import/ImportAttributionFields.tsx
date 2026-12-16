// Whose writing the import is. An external source's notes become excerpts of that document, each
// carrying its title, kind and its own pages. Title and kind are filled in from the picked file;
// the writer can change them before importing. Where the notes go is a separate question (Placement).

import { useId } from 'react';
import { SegmentedChoice } from '../../components/SegmentedChoice';
import { SOURCE_KIND_LABELS, sourceKindLabel } from '../../lib/noteSource';
import { MISSING_SOURCE_TITLE_REASON, SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON, type ImportSourceChoice } from './importSourceChoice';

type Attribution = 'own' | 'external';

const ATTRIBUTIONS = [
  { value: 'own', label: 'My writing' },
  { value: 'external', label: 'External source' },
] as const satisfies readonly { value: Attribution; label: string }[];

interface ImportAttributionFieldsProps {
  choice: ImportSourceChoice;
  onChange: (choice: ImportSourceChoice) => void;
  /** Locked while a preview or commit runs: the commit reads the choice it started with. */
  disabled: boolean;
}

export function ImportAttributionFields({ choice, onChange, disabled }: ImportAttributionFieldsProps) {
  const fieldIdPrefix = useId();
  const kindIsListed = Object.hasOwn(SOURCE_KIND_LABELS, choice.kind);
  const titleMissing = choice.importAsSource && !choice.title.trim();
  const lockedForRetry = choice.pendingRetry !== null;
  return (
    <fieldset className="ti-attribution" disabled={disabled || lockedForRetry}>
      <SegmentedChoice
        label="Who wrote this?"
        options={ATTRIBUTIONS}
        value={choice.importAsSource ? 'external' : 'own'}
        onChange={(attribution: Attribution) => onChange({ ...choice, importAsSource: attribution === 'external' })}
      />
      {lockedForRetry && <p className="ti-form__hint">{SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON}</p>}
      {choice.importAsSource && (
        <>
          <div className="ti-attribution__source">
            <label className="ti-field" htmlFor={`${fieldIdPrefix}-title`}>
              <span>Source title</span>
              <input
                id={`${fieldIdPrefix}-title`}
                type="text"
                value={choice.title}
                placeholder="e.g. Chen et al. 2024"
                aria-invalid={titleMissing}
                aria-describedby={`${fieldIdPrefix}-effect`}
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
          </div>
          <p className={titleMissing ? 'ti-form__hint ti-form__hint--problem' : 'ti-form__hint'} id={`${fieldIdPrefix}-effect`}>
            {titleMissing ? MISSING_SOURCE_TITLE_REASON
              : 'Each note will credit this source, with its pages where the file has them. The file itself is not kept.'}
          </p>
        </>
      )}
    </fieldset>
  );
}
