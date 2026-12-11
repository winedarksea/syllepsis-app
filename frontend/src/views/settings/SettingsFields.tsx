// Layout primitives shared by the Settings panels.

import { useId } from 'react';

export function Field({ label, hint, children }: { label: string; hint?: React.ReactNode; children: React.ReactNode }) {
  const titleId = useId();
  const hintId = useId();
  return (
    <div className="sv-field">
      <div className="sv-field-label">
        <span id={titleId}>{label}</span>
        {hint && <span className="sv-field-hint" id={hintId}>{hint}</span>}
      </div>
      <div className="sv-field-control" role="group" aria-labelledby={titleId} aria-describedby={hint ? hintId : undefined}>
        {children}
      </div>
    </div>
  );
}

export function Toggle({ checked, onChange, disabled = false }: {
  checked: boolean;
  onChange: (b: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      className={`sv-toggle ${checked ? 'on' : ''}`}
      onClick={() => onChange(!checked)}
    >
      <span className="sv-toggle-knob" />
    </button>
  );
}
