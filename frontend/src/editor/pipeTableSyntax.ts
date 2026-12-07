// GFM pipe table line shapes, shared by the table import (noteMarkdown) and the export escapes for
// text shaped like a table row (noteMarkupShapeEscapes).

/** A line that can be a table row: starts and ends with `|`. */
export const PIPE_TABLE_ROW = /^\s*\|.*\|\s*$/;
/** The `|---|:--:|` line that must follow a table's header row. Outer pipes are optional. */
export const PIPE_TABLE_SEPARATOR = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;
