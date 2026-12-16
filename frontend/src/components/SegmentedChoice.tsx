// One choice of a few, all in view: a strip of segments (styles/buttons.css .segmented) with a
// check on the chosen one, so it reads without color. `label` names the strip; it is shown above
// unless `labelHidden`.

import { useId, type ReactNode } from 'react';
import { Icon } from './Icon';
import './SegmentedChoice.css';

const SELECTED_CHECK_ICON_SIZE = 14;

export interface SegmentedChoiceOption<Value extends string> {
  value: Value;
  label: ReactNode;
}

interface SegmentedChoiceProps<Value extends string> {
  label: string;
  labelHidden?: boolean;
  options: readonly SegmentedChoiceOption<Value>[];
  value: Value;
  onChange: (value: Value) => void;
  disabled?: boolean;
  className?: string;
}

export function SegmentedChoice<Value extends string>({
  label, labelHidden = false, options, value, onChange, disabled = false, className,
}: SegmentedChoiceProps<Value>) {
  const labelId = useId();
  return (
    <div
      className={['segmented-choice', className].filter(Boolean).join(' ')}
      role="group"
      aria-label={labelHidden ? label : undefined}
      aria-labelledby={labelHidden ? undefined : labelId}
    >
      {!labelHidden && <span className="segmented-choice__label" id={labelId}>{label}</span>}
      <div className="segmented segmented-choice__strip">
        {options.map((option) => {
          const selected = option.value === value;
          return (
            <button
              key={option.value}
              type="button"
              className="segmented__item"
              aria-pressed={selected}
              disabled={disabled}
              onClick={() => { if (!selected) onChange(option.value); }}
            >
              {selected && <Icon name="check" size={SELECTED_CHECK_ICON_SIZE} />}
              {option.label}
            </button>
          );
        })}
      </div>
    </div>
  );
}
