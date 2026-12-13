// Where the Graph was looking and what it had selected, per book, so opening a note and coming
// Back lands on the same view of the map. The Graph unmounts whenever the editor opens, so this
// lives at module level rather than in component state. Memory only, like the reading trail: it
// does not survive a restart, and it never holds note text (ids, a cluster label, a camera).

import type { GraphCamera } from '../graphGeometry';
import type { StoredGraphSelection } from './graphSelection';

export const INITIAL_GRAPH_CAMERA: GraphCamera = { x: 0, y: 0, zoom: 1 };

interface RememberedGraphView {
  camera: GraphCamera;
  selection: StoredGraphSelection | null;
}

const rememberedGraphViewByBookPath = new Map<string, RememberedGraphView>();

function rememberedFor(bookPath: string): RememberedGraphView {
  return rememberedGraphViewByBookPath.get(bookPath) ?? { camera: INITIAL_GRAPH_CAMERA, selection: null };
}

export function recallGraphCamera(bookPath: string | null): GraphCamera {
  return bookPath === null ? INITIAL_GRAPH_CAMERA : rememberedFor(bookPath).camera;
}

export function rememberGraphCamera(bookPath: string | null, camera: GraphCamera): void {
  if (bookPath === null) return;
  rememberedGraphViewByBookPath.set(bookPath, { ...rememberedFor(bookPath), camera });
}

export function recallGraphSelection(bookPath: string | null): StoredGraphSelection | null {
  return bookPath === null ? null : rememberedFor(bookPath).selection;
}

export function rememberGraphSelection(bookPath: string | null, selection: StoredGraphSelection | null): void {
  if (bookPath === null) return;
  rememberedGraphViewByBookPath.set(bookPath, { ...rememberedFor(bookPath), selection });
}

/** Tests only: every book back to the untouched view. */
export function forgetAllGraphViewMemory(): void {
  rememberedGraphViewByBookPath.clear();
}
