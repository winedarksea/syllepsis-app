// Turns a rejected Tauri `invoke` (or any thrown value) into a short line for the UI plus the raw
// text for a disclosure. Deliberately no pattern-matching on error text: the summary is just the
// first line, so nothing the backend said is hidden or reworded.

export interface DescribedError {
  /** First non-blank line of the error, capped so it fits a toast or an inline error row. */
  summary: string;
  /** The full raw text, present only when it says more than the summary. */
  detail?: string;
}

export const DESCRIBE_ERROR_CONFIG = {
  summaryMaxCharacters: 160,
  emptyErrorSummary: 'Unknown error',
} as const;

const ELLIPSIS = '…';

/** Tauri commands reject with plain strings; JS code throws Errors; some bridges reject with
 * `{ message }` objects. Anything else is serialised so its content still reaches the user. */
function rawErrorText(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  if (error && typeof error === 'object' && 'message' in error && typeof error.message === 'string') {
    return error.message;
  }
  if (error === undefined || error === null) return '';
  try {
    const serialised = JSON.stringify(error);
    if (serialised !== undefined) return serialised;
  } catch {
    // Circular or otherwise unserialisable: String() below still says something.
  }
  return String(error);
}

export function describeError(error: unknown): DescribedError {
  const raw = rawErrorText(error).trim();
  const firstLine = raw.split(/\r?\n/).map((line) => line.trim()).find((line) => line.length > 0) ?? '';
  if (!firstLine) return { summary: DESCRIBE_ERROR_CONFIG.emptyErrorSummary };
  const { summaryMaxCharacters } = DESCRIBE_ERROR_CONFIG;
  const summary = firstLine.length > summaryMaxCharacters
    ? `${firstLine.slice(0, summaryMaxCharacters - ELLIPSIS.length).trimEnd()}${ELLIPSIS}`
    : firstLine;
  return summary === raw ? { summary } : { summary, detail: raw };
}
