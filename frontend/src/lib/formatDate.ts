// One date vocabulary for every list (Notebox, Search, Category, Kanban), for the relative
// "5m ago" labels (Stats, editor activity, LLM job tray) and for absolute date-times (lock
// deadlines, last-run stamps, note created/updated).

export type DateInput = string | number | Date;

const CALENDAR_DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;

const localListDateFormatter = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' });
// A bare `YYYY-MM-DD` parses as UTC midnight; formatting it in local time would show the
// previous day west of Greenwich, so calendar dates are formatted in UTC.
const calendarListDateFormatter = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeZone: 'UTC' });

function timestampOf(value: DateInput): number {
  if (value instanceof Date) return value.getTime();
  if (typeof value === 'number') return value;
  return Date.parse(value);
}

/** Medium date ("Nov 21, 2026"); null when the value is missing or unparseable. */
export function formatListDate(value: DateInput | null | undefined): string | null {
  if (value === null || value === undefined || value === '') return null;
  const timestamp = timestampOf(value);
  if (!Number.isFinite(timestamp)) return null;
  const formatter = typeof value === 'string' && CALENDAR_DATE_PATTERN.test(value)
    ? calendarListDateFormatter
    : localListDateFormatter;
  return formatter.format(timestamp);
}

/**
 * How much of an absolute timestamp to show: `minute` is "Nov 21, 2026, 3:04 PM", `day` is
 * "Nov 21, 2026", `monthDay` is "Nov 21" (compact task dates where the year is implied).
 */
export type DateTimePrecision = 'minute' | 'day' | 'monthDay';

const DATE_TIME_FORMAT_OPTIONS: Record<DateTimePrecision, Intl.DateTimeFormatOptions> = {
  minute: { dateStyle: 'medium', timeStyle: 'short' },
  day: { dateStyle: 'medium' },
  monthDay: { month: 'short', day: 'numeric' },
};

function buildDateTimeFormatters(timeZone?: string): Record<DateTimePrecision, Intl.DateTimeFormat> {
  const formatterFor = (precision: DateTimePrecision) =>
    new Intl.DateTimeFormat(undefined, { ...DATE_TIME_FORMAT_OPTIONS[precision], timeZone });
  return { minute: formatterFor('minute'), day: formatterFor('day'), monthDay: formatterFor('monthDay') };
}

const localDateTimeFormatters = buildDateTimeFormatters();
const calendarDateTimeFormatters = buildDateTimeFormatters('UTC');

/**
 * Absolute timestamp in the user's locale. A bare `YYYY-MM-DD` has no time of day, so it is shown
 * to the day at most and in UTC (same off-by-one reason as `formatListDate`). An unparseable
 * string is returned unchanged so a bad value stays visible; a missing value is ''.
 */
export function formatDateTime(
  value: DateInput | null | undefined,
  precision: DateTimePrecision = 'minute',
): string {
  if (value === null || value === undefined || value === '') return '';
  const timestamp = timestampOf(value);
  if (!Number.isFinite(timestamp)) return typeof value === 'string' ? value : '';
  if (typeof value === 'string' && CALENDAR_DATE_PATTERN.test(value)) {
    const calendarPrecision = precision === 'minute' ? 'day' : precision;
    return calendarDateTimeFormatters[calendarPrecision].format(timestamp);
  }
  return localDateTimeFormatters[precision].format(timestamp);
}

/** Shortest date that cannot be misread: "Nov 21" this year, "Nov 21, 2025" in any other. Null
 * when the value is missing or unparseable. */
export function formatCompactListDate(value: DateInput | null | undefined): string | null {
  if (value === null || value === undefined || value === '') return null;
  const timestamp = timestampOf(value);
  if (!Number.isFinite(timestamp)) return null;
  const isCalendarDate = typeof value === 'string' && CALENDAR_DATE_PATTERN.test(value);
  const year = isCalendarDate ? new Date(timestamp).getUTCFullYear() : new Date(timestamp).getFullYear();
  return formatDateTime(value, year === new Date().getFullYear() ? 'monthDay' : 'day');
}

const MILLISECONDS_PER_SECOND = 1000;
const SECONDS_PER_MINUTE = 60;
const MINUTES_PER_HOUR = 60;
const HOURS_PER_DAY = 24;
/** Under this many seconds the label is "just now". */
export const RELATIVE_JUST_NOW_LIMIT_SECONDS = 60;
/** Hours run up to two days, so "yesterday evening" still reads as hours rather than "1d". */
export const RELATIVE_HOURS_LIMIT_HOURS = 48;
/** From this many days on, a day count stops being useful and the list date is shown. */
export const RELATIVE_DAYS_LIMIT_DAYS = 30;

/**
 * "just now", "5m ago", "3h ago", "12d ago", then the list date. Future times (clock skew)
 * read as "just now". An unparseable string is returned unchanged so a bad value stays visible.
 */
export function formatRelativeTime(value: DateInput): string {
  const timestamp = timestampOf(value);
  if (!Number.isFinite(timestamp)) return typeof value === 'string' ? value : '';
  const seconds = Math.max(0, Math.floor((Date.now() - timestamp) / MILLISECONDS_PER_SECOND));
  if (seconds < RELATIVE_JUST_NOW_LIMIT_SECONDS) return 'just now';
  const minutes = Math.floor(seconds / SECONDS_PER_MINUTE);
  if (minutes < MINUTES_PER_HOUR) return `${minutes}m ago`;
  const hours = Math.floor(minutes / MINUTES_PER_HOUR);
  if (hours < RELATIVE_HOURS_LIMIT_HOURS) return `${hours}h ago`;
  const days = Math.floor(hours / HOURS_PER_DAY);
  if (days < RELATIVE_DAYS_LIMIT_DAYS) return `${days}d ago`;
  return formatListDate(timestamp) ?? '';
}
