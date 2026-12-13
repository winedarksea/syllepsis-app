// What Search's "Copy link" and "Copy passage link" put on the clipboard: a titled note link in
// the stored form, `[Title](syllepsis://note/<id>)`, and for a passage `#<heading-slug>` of the
// section it sits in (the backend computes the slug with the shared heading rule).

import { noteLinkMarkdown } from '../../lib/noteLinks';
import type { SearchHit, SearchHitPassage } from '../../types';
import { searchHitTitle } from './searchHitTitle';

/** Separates the note title from the heading in a passage link's text. */
const PASSAGE_LINK_TEXT_SEPARATOR = ' › ';

export type HeadedPassage = SearchHitPassage & { heading: string; heading_slug: string };

/** The best passage that sits under a heading, so a link can land on its section. */
export function linkablePassageOf(hit: SearchHit): HeadedPassage | null {
  const passage = hit.passages.find((candidate) => candidate.heading !== null && candidate.heading_slug !== null);
  return (passage as HeadedPassage | undefined) ?? null;
}

export function searchHitNoteLinkMarkdown(hit: SearchHit): string {
  return noteLinkMarkdown(searchHitTitle(hit), hit.note_id);
}

export function searchHitPassageLinkMarkdown(hit: SearchHit, passage: HeadedPassage): string {
  return noteLinkMarkdown(`${searchHitTitle(hit)}${PASSAGE_LINK_TEXT_SEPARATOR}${passage.heading}`, hit.note_id, passage.heading_slug);
}
