// Turns an `update_*_config` rejection (Rust `ConfigCommandError`) into what callers handle: a
// `StaleConfigError` carrying the file's current config, or a plain message string, so existing
// `String(error)` reporting keeps working for every other failure.

import type { BookConfig, ConfigCommandError } from '../types';

/** `_config.yaml` changed outside the app since the settings were loaded; nothing was saved.
 * `current` is the config now live in the backend (with its revision). */
export class StaleConfigError extends Error {
  readonly current: BookConfig;

  constructor(current: BookConfig) {
    super('_config.yaml changed outside the app since these settings were loaded');
    this.name = 'StaleConfigError';
    this.current = current;
  }
}

function isConfigCommandError(error: unknown): error is ConfigCommandError {
  if (typeof error !== 'object' || error === null) return false;
  const kind = (error as { kind?: unknown }).kind;
  return kind === 'stale_config' || kind === 'failed';
}

export function toConfigUpdateError(error: unknown): unknown {
  if (!isConfigCommandError(error)) return error;
  return error.kind === 'stale_config' ? new StaleConfigError(error.current) : error.message;
}
