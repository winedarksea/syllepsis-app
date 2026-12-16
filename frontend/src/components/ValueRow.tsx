// Form rows for named choices: the name at the start, the current value at the end, the whole row a
// touch target. ValueSelectRow opens the platform's own picker; DisclosureRow opens what it names
// right below it. Both share SwitchRow's measures, so the three stack into one ruled list.

import { useId, type ReactNode } from 'react';
import { Icon } from './Icon';
import './ValueRow.css';

const DISCLOSURE_CHEVRON_ICON_SIZE = 18;

export interface ValueSelectOption<Value extends string> {
  value: Value;
  label: string;
}

interface ValueSelectRowProps<Value extends string> {
  label: string;
  options: readonly ValueSelectOption<Value>[];
  value: Value;
  onChange: (value: Value) => void;
  disabled?: boolean;
  /** What the choice means, or why it cannot be changed. */
  description?: ReactNode;
  /** The id of a description shown elsewhere, when one line covers several rows. */
  describedBy?: string;
  /** Names the description so another row can point at it. */
  descriptionId?: string;
}

export function ValueSelectRow<Value extends string>({
  label, options, value, onChange, disabled = false, description, describedBy, descriptionId: givenDescriptionId,
}: ValueSelectRowProps<Value>) {
  const ownDescriptionId = useId();
  const descriptionId = givenDescriptionId ?? ownDescriptionId;
  return (
    <div className="value-row-group">
      <label className="value-row">
        <span className="value-row__label">{label}</span>
        <select
          className="value-row__select"
          value={value}
          disabled={disabled}
          aria-describedby={description ? descriptionId : describedBy}
          onChange={(event) => onChange(event.target.value as Value)}
        >
          {options.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}
        </select>
      </label>
      {description && <p className="value-row__description" id={descriptionId}>{description}</p>}
    </div>
  );
}

interface DisclosureRowProps {
  label: string;
  /** What is inside, or chosen inside, while it is closed. */
  value?: string;
  open: boolean;
  onToggle: () => void;
  children: ReactNode;
}

export function DisclosureRow({ label, value, open, onToggle, children }: DisclosureRowProps) {
  const contentId = useId();
  return (
    <div className="value-row-group">
      <button
        type="button"
        className="value-row value-row--button"
        aria-expanded={open}
        aria-controls={open ? contentId : undefined}
        onClick={onToggle}
      >
        <span className="value-row__label">{label}</span>
        {' '}
        {value && <span className="value-row__value">{value}</span>}
        <span className="value-row__chevron" data-open={open}>
          <Icon name="chevron_right" size={DISCLOSURE_CHEVRON_ICON_SIZE} />
        </span>
      </button>
      {open && <div className="value-row__content" id={contentId}>{children}</div>}
    </div>
  );
}
