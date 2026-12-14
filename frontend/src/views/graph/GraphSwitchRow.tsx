// A labelled on/off row for the graph settings sheet: the whole row is the touch target.

export function GraphSwitchRow({ label, checked, onChange }: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      className="gv-settings-row gv-switch-row"
      onClick={() => onChange(!checked)}
    >
      <span>{label}</span>
      <span className={`gv-switch${checked ? ' on' : ''}`} aria-hidden="true">
        <span className="gv-switch-knob" />
      </span>
    </button>
  );
}
