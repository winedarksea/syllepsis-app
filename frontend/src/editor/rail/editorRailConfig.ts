// The editor rail's tunables: when it docks beside the note, and how its sections read.

export const EDITOR_RAIL_CONFIG = {
  /** The editor's own width (sidebar excluded) from which the rail docks to the right of the note.
   * A 1280px window with the sidebar open leaves about 1060px, so it docks there; phones and
   * narrow windows keep the overlay commentary and the related strip under the note. */
  minimumEditorWidthForRailPixels: 1040,
  /** Outline entries deeper than this are indented no further, so deep nesting stays readable. */
  maximumOutlineIndentLevel: 4,
  outlineMenuIconSizePixels: 18,
} as const;

export const EDITOR_RAIL_SECTION_LABELS = {
  outline: 'Outline',
  related: 'Related',
  links: 'Links',
  commentary: 'Commentary',
} as const;

export type EditorRailSectionId = keyof typeof EDITOR_RAIL_SECTION_LABELS;

/** Outline and Links to are read from the body, which a PIN-locked note keeps hidden: say so
 * rather than claim the note has no headings or links. */
export const LOCKED_NOTE_RAIL_NOTICE = 'Hidden while this note is locked.';
