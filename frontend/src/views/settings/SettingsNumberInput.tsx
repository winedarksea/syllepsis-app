import { useEffect, useState } from 'react';
import { parseSettingNumberText } from './numberFields';
import type { SettingNumberRange } from './settingsNumberRanges';

function validationMessageFor(text: string, range: SettingNumberRange): string | null {
  const parsed = parseSettingNumberText(text, range);
  return parsed.kind === 'invalid' ? parsed.message : null;
}

/**
 * Numeric settings input. Keeps the raw text locally so an empty or invalid entry stays visible
 * with an inline error (instead of being coerced to 0); only valid numbers reach `onChange`.
 * Validity is reported to the panel through `onFieldValidity` so it can block Save.
 */
export function SettingsNumberInput({ field, value, range, step, onChange, onFieldValidity }: {
  field: string;
  value: number;
  range: SettingNumberRange;
  step?: number;
  onChange: (value: number) => void;
  onFieldValidity: (field: string, message: string | null) => void;
}) {
  const [text, setText] = useState(String(value));
  // A stored value can already be out of range (hand-edited `_config.yaml`), so validate it too.
  const [validationMessage, setValidationMessage] = useState(() => validationMessageFor(String(value), range));
  const [lastSeenValue, setLastSeenValue] = useState(value);
  const [lastSeenRange, setLastSeenRange] = useState(range);

  // When the value changes from outside (draft reset after save, config reload) rather than as the
  // echo of this field's own valid edit, show the new value and drop any stale error.
  if (value !== lastSeenValue) {
    setLastSeenValue(value);
    const parsedText = parseSettingNumberText(text, range);
    if (parsedText.kind !== 'valid' || parsedText.value !== value) {
      setText(String(value));
      setValidationMessage(validationMessageFor(String(value), range));
    }
  }

  // A range can depend on other fields (the document-token cap follows the selected model, and
  // is wider until models load): judge what is typed against the range in force now.
  if (range.minimum !== lastSeenRange.minimum || range.maximum !== lastSeenRange.maximum) {
    setLastSeenRange(range);
    setValidationMessage(validationMessageFor(text, range));
  }

  useEffect(() => {
    onFieldValidity(field, validationMessage);
  }, [field, validationMessage, onFieldValidity]);
  useEffect(() => () => onFieldValidity(field, null), [field, onFieldValidity]);

  const handleChange = (rawText: string) => {
    setText(rawText);
    const parsed = parseSettingNumberText(rawText, range);
    if (parsed.kind === 'valid') {
      setValidationMessage(null);
      onChange(parsed.value);
    } else {
      setValidationMessage(parsed.message);
    }
  };

  return (
    <span className="sv-number-field">
      <input
        type="number"
        className="sv-input sv-input-num"
        value={text}
        step={step ?? 1}
        min={range.minimum}
        max={range.maximum}
        aria-invalid={validationMessage !== null}
        onChange={(event) => handleChange(event.target.value)}
      />
      {validationMessage && <span className="sv-update-error" role="alert">{validationMessage}</span>}
    </span>
  );
}
