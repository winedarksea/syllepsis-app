// Operational limits of the markdown export's escape search and its round-trip oracle.

export const NOTE_MARKDOWN_ESCAPING_CONFIG = {
  /** Characters (candidates plus results) the round-trip cache holds per transformer set; it is
   *  cleared wholesale when a new result would exceed this. Bounded by size, not entry count, so a
   *  few huge blocks cannot pin a lot of memory. */
  maximumCachedRoundTripCharacters: 4_000_000,
  /** Highest number of unescape passes a text node is protected against. */
  maximumProtectionLevel: 4,
  /** Round trips spent per block adjusting protection levels before settling for the defaults. */
  maximumProtectionLevelSearchRoundTrips: 24,
} as const;
