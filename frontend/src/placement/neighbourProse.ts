// The sentences a placed note would sit between. Supplied by a caller that already holds the
// book's text (Book View); the preview itself only names the neighbours.

/** The side of the neighbour that touches the placed note. */
export type NeighbourEdge = 'last-sentence' | 'first-sentence';

export type NeighbourProse =
  | { kind: 'sentence'; text: string }
  /** Locked, empty or without prose: says which, and never quotes. */
  | { kind: 'no-text'; label: string };

/** Null when the caller does not hold that note's text. */
export type NeighbourProseLookup = (noteId: string, edge: NeighbourEdge) => NeighbourProse | null;
