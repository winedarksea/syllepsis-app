// The user's local calendar day as `YYYY-MM-DD`. Task commands take it from the client because
// "today" (started/completed stamps, `aged_out`) is the user's day, not the backend's UTC day.

const MONTH_AND_DAY_DIGITS = 2;

export function localDateString(now: Date = new Date()): string {
  const month = String(now.getMonth() + 1).padStart(MONTH_AND_DAY_DIGITS, '0');
  const day = String(now.getDate()).padStart(MONTH_AND_DAY_DIGITS, '0');
  return `${now.getFullYear()}-${month}-${day}`;
}
