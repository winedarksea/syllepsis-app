// A labelled on/off row whose whole width is the touch target: the name first, an optional line
// saying what it does, and a switch at the end. The knob's side shows the state, so it reads
// without color. `mixed` is for a switch that stands for several others ("Private"): some are on.

import { useId } from 'react';
import './SwitchRow.css';

interface SwitchRowProps {
  label: string;
  /** What turning it on does, or why it cannot be changed. */
  description?: string;
  checked: boolean;
  /** Some, not all, of what this switch covers is on; shown as a centred knob. */
  mixed?: boolean;
  /** Names the state beside the switch where on/off alone would not say enough. */
  stateText?: string;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
  className?: string;
}

export function SwitchRow({
  label, description, checked, mixed = false, stateText, disabled = false, onChange, className,
}: SwitchRowProps) {
  const descriptionId = useId();
  const trackState = mixed ? ' switch-row__track--mixed' : checked ? ' switch-row__track--on' : '';
  return (
    <button
      type="button"
      // ARIA switches have no mixed state; a checkbox does.
      role={mixed ? 'checkbox' : 'switch'}
      aria-checked={mixed ? 'mixed' : checked}
      aria-label={label}
      aria-describedby={description ? descriptionId : undefined}
      className={['switch-row', className].filter(Boolean).join(' ')}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    >
      <span className="switch-row__text">
        <span className="switch-row__label">{label}</span>
        {description && <span className="switch-row__description" id={descriptionId}>{description}</span>}
      </span>
      {stateText && <span className="switch-row__state">{stateText}</span>}
      <span className={`switch-row__track${trackState}`} aria-hidden="true">
        <span className="switch-row__knob" />
      </span>
    </button>
  );
}
