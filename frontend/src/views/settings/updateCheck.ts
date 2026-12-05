// User-initiated update check for Settings. Unlike `checkForUpdate` in `lib/updater.ts` (which
// swallows failures so the silent startup check never bothers anyone), a failure here is shown:
// the person explicitly asked, and "You're up to date" after an offline or misconfigured check
// would be false.

import { check, type Update } from '@tauri-apps/plugin-updater';

export type ManualUpdateCheckResult =
  | { kind: 'available'; update: Update }
  | { kind: 'up-to-date' }
  | { kind: 'failed'; message: string };

export async function checkForUpdateReportingFailure(): Promise<ManualUpdateCheckResult> {
  try {
    const update = await check();
    return update && update.available ? { kind: 'available', update } : { kind: 'up-to-date' };
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    return { kind: 'failed', message: `Update check failed: ${reason}` };
  }
}
