// Mirrors syllepsis_core::app::commands::placement_suggestions and the tauri placement commands.

import type { NoteDto } from '../types';

/** A sorted note the queried note could be inserted after. */
export interface PlacementAnchor {
  note_id: string;
  title: string;
  summary: string;
  /** First non-blank body line, so an untitled anchor can be told apart. */
  body_first_line: string;
  /** Chapter headings down to the anchor's section; empty for a loose sorted note. */
  chapter_path: string[];
  /** Raw centroid cosine. */
  similarity: number;
}

export interface CategorySuggestion {
  name: string;
  heading: string;
  similarity: number;
}

/** Suggestions for one requested note; empty for a gated or not-yet-embedded note. */
export interface PlacementSuggestions {
  note_id: string;
  /** Best first. */
  anchors: PlacementAnchor[];
  category: CategorySuggestion | null;
}

export interface InsertNoteAfterResult {
  /** The moved note as saved. */
  note: NoteDto;
  /** Notes that followed the anchor and now follow the moved note. */
  repositioned_note_ids: string[];
  /** Successors that could not be moved. */
  warnings: string[];
}
