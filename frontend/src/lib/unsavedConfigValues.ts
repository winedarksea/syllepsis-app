// The values a refused (stale) settings save would have written, so the notice can show the user
// what to re-apply instead of the draft silently resetting to the file's values.

/** One field the user changed in a draft that was not saved. `path` is dotted from the section. */
export interface UnsavedConfigValue {
  path: string;
  unsavedValue: unknown;
  fileValue: unknown;
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Leaves of `draft` that differ from `loaded` (what the form started from), paired with the
 * value the file now holds at the same path. Arrays and scalars compare as whole values. */
export function unsavedConfigValues(path: string, draft: unknown, loaded: unknown, onDisk: unknown): UnsavedConfigValue[] {
  if (isPlainObject(draft) && isPlainObject(loaded)) {
    const onDiskObject = isPlainObject(onDisk) ? onDisk : {};
    return Object.keys(draft).flatMap((key) =>
      unsavedConfigValues(`${path}.${key}`, draft[key], loaded[key], onDiskObject[key]));
  }
  if (JSON.stringify(draft) === JSON.stringify(loaded)) return [];
  return [{ path, unsavedValue: draft, fileValue: onDisk }];
}

function displayValue(value: unknown): string {
  return value === undefined ? '(not set)' : JSON.stringify(value);
}

/** e.g. "Your unsaved value: cleanup.deletion_delay_days = 7 (the file now says 45)." */
export function describeUnsavedConfigValues(values: UnsavedConfigValue[]): string {
  if (values.length === 0) return '';
  const label = values.length === 1 ? 'Your unsaved value' : 'Your unsaved values';
  const parts = values.map((value) =>
    `${value.path} = ${displayValue(value.unsavedValue)} (the file now says ${displayValue(value.fileValue)})`);
  return `${label}: ${parts.join('; ')}.`;
}
