// Parsing and per-panel error tracking for numeric settings fields.
//
// An empty field used to save as 0, which for `deletion_delay_days` purged the whole Trash. Every
// numeric field now parses its raw text here: empty, non-numeric, fractional-where-integer, and
// out-of-range text is invalid and never reaches the draft that Save sends.

import { useCallback, useState } from 'react';
import type { SettingNumberRange } from './settingsNumberRanges';

export type ParsedSettingNumber =
  | { kind: 'valid'; value: number }
  | { kind: 'invalid'; message: string };

export function parseSettingNumberText(text: string, range: SettingNumberRange): ParsedSettingNumber {
  const trimmed = text.trim();
  if (trimmed === '') return { kind: 'invalid', message: 'Enter a value.' };
  const value = Number(trimmed);
  if (!Number.isFinite(value)) return { kind: 'invalid', message: 'Enter a number.' };
  if (range.integer && !Number.isInteger(value)) return { kind: 'invalid', message: 'Enter a whole number.' };
  if (value < range.minimum || value > range.maximum) {
    return { kind: 'invalid', message: `Must be between ${range.minimum} and ${range.maximum}.` };
  }
  return { kind: 'valid', value };
}

/**
 * Tracks which numeric fields in one settings panel currently hold invalid text, so the panel can
 * disable Save while any field is invalid. Fields report via `reportFieldValidity(field, message)`
 * with `null` meaning valid.
 */
export function useNumberFieldErrors() {
  const [invalidFieldMessages, setInvalidFieldMessages] = useState<Record<string, string>>({});
  const reportFieldValidity = useCallback((field: string, message: string | null) => {
    setInvalidFieldMessages((previous) => {
      if (message === null) {
        if (!(field in previous)) return previous;
        const { [field]: _cleared, ...remaining } = previous;
        return remaining;
      }
      if (previous[field] === message) return previous;
      return { ...previous, [field]: message };
    });
  }, []);
  return { hasInvalidNumberFields: Object.keys(invalidFieldMessages).length > 0, reportFieldValidity };
}
