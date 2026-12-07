// Turns an `update_*_config` rejection (Rust `ConfigCommandError`) into what callers handle: a
// `StaleConfigError` carrying the file's current config, an `UnparseableConfigError` carrying the
// file-error reason, or a plain message string, so existing `String(error)` reporting keeps
// working for every other failure.

import type { BookConfig, ConfigCommandError } from '../types';
import type { UnsavedConfigValue } from './unsavedConfigValues';

/** `_config.yaml` changed outside the app since the settings were loaded; nothing was saved.
 * `current` is the config now live in the backend (with its revision); `unsavedValues` are the
 * user's edits that were refused, filled in by the save queue that knows the draft. */
export class StaleConfigError extends Error {
  readonly current: BookConfig;
  readonly unsavedValues: UnsavedConfigValue[];

  constructor(current: BookConfig, unsavedValues: UnsavedConfigValue[] = []) {
    super('_config.yaml changed outside the app since these settings were loaded');
    this.name = 'StaleConfigError';
    this.current = current;
    this.unsavedValues = unsavedValues;
  }
}

/** `_config.yaml` on disk does not parse, so nothing was written. `configFileError` is the reason
 * the Settings banner shows (the backend now reports it from `get_book_config` too). */
export class UnparseableConfigError extends Error {
  readonly configFileError: string;

  constructor(message: string, configFileError: string) {
    super(message);
    this.name = 'UnparseableConfigError';
    this.configFileError = configFileError;
  }
}

const CONFIG_COMMAND_ERROR_KINDS = new Set(['stale_config', 'unparseable_config', 'other_book_open', 'failed']);

function isConfigCommandError(error: unknown): error is ConfigCommandError {
  if (typeof error !== 'object' || error === null) return false;
  const kind = (error as { kind?: unknown }).kind;
  return typeof kind === 'string' && CONFIG_COMMAND_ERROR_KINDS.has(kind);
}

export function toConfigUpdateError(error: unknown): unknown {
  if (!isConfigCommandError(error)) return error;
  switch (error.kind) {
    case 'stale_config': return new StaleConfigError(error.current);
    case 'unparseable_config': return new UnparseableConfigError(error.message, error.config_file_error);
    default: return error.message;
  }
}
