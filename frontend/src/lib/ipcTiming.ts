// The app's single invoke entry point, plus opt-in IPC timing for profiling note switching on a
// device (scripts/android-device-test/cdp.mjs `switch`). Timing is off unless `localStorage['syllepsis.ipcTiming'] === '1'`; checked per call so the
// benchmark can turn it on without a reload. Also owns the paint marks the benchmark waits for.

import { invoke as tauriInvoke, type InvokeArgs, type InvokeOptions } from '@tauri-apps/api/core';
import { recordInvokedCommand } from './ipcWriteRevision';

export const IPC_TIMING_STORAGE_KEY = 'syllepsis.ipcTiming';
/** Oldest entries are dropped past this, so a forgotten flag can't grow memory without bound. */
export const IPC_TIMING_MAX_ENTRIES = 2000;

export interface IpcTimingEntry {
  cmd: string;
  startMs: number;
  durationMs: number;
  ok: boolean;
}

declare global {
  interface Window {
    __syllepsisIpcTimings?: IpcTimingEntry[];
  }
}

function ipcTimingEnabled(): boolean {
  try {
    return typeof window !== 'undefined' && window.localStorage?.getItem(IPC_TIMING_STORAGE_KEY) === '1';
  } catch {
    return false;
  }
}

function recordIpcTiming(entry: IpcTimingEntry) {
  const timings = (window.__syllepsisIpcTimings ??= []);
  timings.push(entry);
  if (timings.length > IPC_TIMING_MAX_ENTRIES) timings.splice(0, timings.length - IPC_TIMING_MAX_ENTRIES);
}

/** Every frontend IPC call goes through here: it notes commands that may write (see
 * ipcWriteRevision.ts) and records durations when IPC timing is on. */
export function invoke<T>(cmd: string, args?: InvokeArgs, options?: InvokeOptions): Promise<T> {
  recordInvokedCommand(cmd);
  if (!ipcTimingEnabled()) return tauriInvoke<T>(cmd, args, options);
  const startMs = performance.now();
  const settle = (ok: boolean) => recordIpcTiming({ cmd, startMs, durationMs: performance.now() - startMs, ok });
  return tauriInvoke<T>(cmd, args, options).then(
    (value) => { settle(true); return value; },
    (error: unknown) => { settle(false); throw error; },
  );
}

export const NOTE_BODY_VISIBLE_MARK = 'note-body-visible';
export const LIST_VIEW_VISIBLE_MARK = 'list-view-visible';

function markSafely(name: string, detail: Record<string, string>) {
  try {
    performance.mark(name, { detail });
  } catch {
    // Older WebViews without mark options; the benchmark is the only reader.
  }
}

/** Call once per note when its body is first on screen (editor or read-mode render). */
export function markNoteBodyVisible(noteId: string) {
  markSafely(NOTE_BODY_VISIBLE_MARK, { noteId });
}

/** Call when a list view (Notebox, Category, Book View) first shows its items. */
export function markListViewVisible(view: string) {
  markSafely(LIST_VIEW_VISIBLE_MARK, { view });
}
