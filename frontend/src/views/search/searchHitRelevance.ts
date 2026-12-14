// The match % on a search row and its hover breakdown. Core computes `relevance`
// (search::results::relevance_from_ranking_signals) so the app and the REST/MCP API agree.

import type { SearchHit } from '../../types';

const RANKING_SIGNAL_DECIMALS = 3;

export function formatSearchRelevancePercent(hit: SearchHit): string {
  return `${Math.round(hit.relevance * 100)}%`;
}

/** Which retrievers contributed, for anyone checking why a note ranked where it did. */
export function searchHitScoreTooltip(hit: SearchHit): string {
  const signals = hit.ranking_signals;
  const fixed = (value: number) => value.toFixed(RANKING_SIGNAL_DECIMALS);
  return (
    `Relevance ${formatSearchRelevancePercent(hit)} | ` +
    `RRF total ${fixed(signals.total)} = ` +
    `exact ${fixed(signals.exact)} + bm25 ${fixed(signals.bm25)} + vector ${fixed(signals.vector)}` +
    (signals.vector_similarity > 0 ? ` | cos ${fixed(signals.vector_similarity)}` : '')
  );
}
