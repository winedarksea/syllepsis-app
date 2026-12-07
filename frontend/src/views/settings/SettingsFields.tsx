// Layout primitives shared by the Settings panels.

export function Field({ label, hint, children }: { label: string; hint?: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className="sv-field">
      <div className="sv-field-label">
        <span>{label}</span>
        {hint && <span className="sv-field-hint">{hint}</span>}
      </div>
      <div className="sv-field-control">{children}</div>
    </div>
  );
}

export function Toggle({ checked, onChange }: { checked: boolean; onChange: (b: boolean) => void }) {
  return (
    <button
      role="switch"
      aria-checked={checked}
      className={`sv-toggle ${checked ? 'on' : ''}`}
      onClick={() => onChange(!checked)}
    >
      <span className="sv-toggle-knob" />
    </button>
  );
}
