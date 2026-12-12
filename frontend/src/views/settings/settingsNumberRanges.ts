// Accepted ranges for every numeric setting shown in Settings.
//
// Book-config ranges mirror the `*_RANGE` constants in
// `crates/syllepsis-core/src/config/validation.rs`, which the backend enforces on every config
// update; keep the two in step. Mirroring them here lets a bad value show an inline error and
// block Save instead of round-tripping to a backend rejection. A minimum of 0 means zero is
// meaningful (e.g. "take effect immediately"); a minimum of 1 marks settings where zero is
// destructive (a 0-day deletion delay purges the whole Trash).

export interface SettingNumberRange {
  minimum: number;
  maximum: number;
  /** Whole numbers only (the backend field is an integer type). */
  integer: boolean;
}

const ONE_HUNDRED_YEARS_IN_DAYS = 36_500;
const TEN_YEARS_IN_HOURS = 87_600;
const ONE_DAY_IN_SECONDS = 86_400;

const wholeNumber = (minimum: number, maximum: number): SettingNumberRange => ({ minimum, maximum, integer: true });
const decimal = (minimum: number, maximum: number): SettingNumberRange => ({ minimum, maximum, integer: false });

export const SETTING_NUMBER_RANGES = {
  cleanup: {
    default_vanish_days: wholeNumber(1, ONE_HUNDRED_YEARS_IN_DAYS),
    deletion_delay_days: wholeNumber(1, ONE_HUNDRED_YEARS_IN_DAYS),
    todo_archive_days: wholeNumber(0, ONE_HUNDRED_YEARS_IN_DAYS),
  },
  privacy: {
    unlock_delay_hours: wholeNumber(0, TEN_YEARS_IN_HOURS),
    confirmation_delay_hours: wholeNumber(0, TEN_YEARS_IN_HOURS),
    pin_idle_relock_minutes: wholeNumber(0, 43_200),
  },
  search: {
    rrf_k: decimal(0, 1_000),
    rrf_vector_weight: decimal(0.01, 100),
    category_upweight: decimal(0, 10),
    bm25_k1: decimal(0, 10),
    bm25_b: decimal(0, 1),
    result_limit: wholeNumber(1, 10_000),
    related_limit: wholeNumber(1, 100),
    duplicate_similarity: decimal(0, 1),
    blind_spot_similarity: decimal(0, 1),
    related_minimum_similarity: decimal(0, 1),
    max_passages_per_hit: wholeNumber(0, 10),
  },
  llm: {
    max_new_tokens: wholeNumber(1, 131_072),
  },
  embedding: {
    // The backend further caps this at the chosen model's native width.
    matryoshka_dims: wholeNumber(1, 8_192),
    // The backend further caps this at the chosen model's context length.
    max_document_tokens: wholeNumber(2_048, 32_768),
  },
  embeddingImages: {
    max_decoded_megapixels: wholeNumber(1, 400),
  },
  sync: {
    external_edit_skew_secs: wholeNumber(0, 3_600),
  },
  // Device-local policy (not book config). Zero is meaningful for both: embed / unload at once.
  // Mirrors the `*_SECONDS_RANGE` constants in `crates/syllepsis-tauri/src/local_ai/device_policy.rs`.
  localAiDevicePolicy: {
    note_embedding_debounce_seconds: wholeNumber(0, ONE_DAY_IN_SECONDS),
    first_embedding_debounce_seconds: wholeNumber(0, ONE_DAY_IN_SECONDS),
    model_idle_unload_seconds: wholeNumber(0, ONE_DAY_IN_SECONDS),
  },
} as const satisfies Record<string, Record<string, SettingNumberRange>>;
