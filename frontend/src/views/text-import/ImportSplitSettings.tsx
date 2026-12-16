// The rules behind the chosen split: how large an outline branch must be to stand alone, or which
// shapes plain text is read for.

import { SwitchRow } from '../../components/SwitchRow';
import type { TextImportOptions } from '../../types';

interface ImportSplitSettingsProps {
  options: TextImportOptions;
  onOptionChange: <K extends keyof TextImportOptions>(key: K, value: TextImportOptions[K]) => void;
}

const DETECTION_RULES = [
  ['detect_headings', 'Headings to sections'],
  ['detect_lists', 'Detect lists'],
  ['detect_tables', 'Detect tables'],
  ['detect_code_blocks', 'Detect code fences'],
  ['convert_indented_lists', 'Indented lines as bullets'],
] as const;

export function ImportSplitSettings({ options, onOptionChange }: ImportSplitSettingsProps) {
  if (options.split_mode !== 'outline') {
    return (
      <div className="value-rows">
        {DETECTION_RULES.map(([rule, label]) => (
          <SwitchRow key={rule} label={label} checked={options[rule]} onChange={(checked) => onOptionChange(rule, checked)} />
        ))}
      </div>
    );
  }
  return (
    <>
      <div className="ti-controls">
        <NumberField
          label="Promote at lines"
          hint="Subtrees with at least this many lines become their own note."
          value={options.outline_promote_min_lines}
          min={2}
          onChange={(value) => onOptionChange('outline_promote_min_lines', value)}
        />
        <NumberField
          label="Promote at characters"
          hint="…or at least this many characters."
          value={options.outline_promote_min_chars}
          min={50}
          step={50}
          onChange={(value) => onOptionChange('outline_promote_min_chars', value)}
        />
        <NumberField
          label="Max promotion depth"
          hint="0 disables subtree promotion."
          value={options.outline_promote_max_depth}
          min={0}
          onChange={(value) => onOptionChange('outline_promote_max_depth', value)}
        />
        <NumberField
          label="Section min children"
          hint="Top-level lines with this many children become categories."
          value={options.outline_category_min_children}
          min={1}
          onChange={(value) => onOptionChange('outline_category_min_children', value)}
        />
      </div>
      <SwitchRow
        label="Group loose top-level lines"
        checked={options.outline_group_loose_lines}
        onChange={(checked) => onOptionChange('outline_group_loose_lines', checked)}
      />
    </>
  );
}

function NumberField({ label, hint, value, min, step, onChange }: {
  label: string;
  hint?: string;
  value: number;
  min?: number;
  step?: number;
  onChange: (value: number) => void;
}) {
  return (
    <label className="ti-field">
      <span>{label}</span>
      <input
        type="number"
        value={value}
        min={min}
        step={step ?? 1}
        onChange={(event) => {
          const next = Number(event.target.value);
          if (Number.isFinite(next)) onChange(Math.max(min ?? 0, Math.floor(next)));
        }}
      />
      {hint && <span className="ti-form__hint">{hint}</span>}
    </label>
  );
}
