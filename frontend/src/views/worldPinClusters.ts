// Groups on-screen pins whose touch targets overlap into numbered markers, so every marker owns
// an unambiguous target and coincident pins (same coordinates) are reachable by title instead of
// one silently winning a distance tie.

export interface ScreenPinPosition {
  /** Index into the overlay's pins. */
  pinIndex: number;
  x: number;
  y: number;
}

export interface PinCluster {
  /** Centroid of the member pins, in the same pixel space as the input. */
  x: number;
  y: number;
  pinIndices: number[];
}

interface MutableCluster extends PinCluster {
  cellKey: string;
  merged: boolean;
}

/** Cluster `positions` so no two resulting centroids are closer than `mergeDistancePx`.
 * Greedy and spatially hashed (cell = merge distance) so a pinch over hundreds of pins stays
 * cheap; repeats merge passes because a centroid moves as members join. Output is ordered by
 * each cluster's smallest pin index so marker order is stable across frames. */
export function clusterPinsByTouchTarget(positions: ScreenPinPosition[], mergeDistancePx: number): PinCluster[] {
  if (mergeDistancePx <= 0) {
    return positions.map((position) => ({ x: position.x, y: position.y, pinIndices: [position.pinIndex] }));
  }
  const cellOf = (x: number, y: number) => `${Math.floor(x / mergeDistancePx)},${Math.floor(y / mergeDistancePx)}`;
  const cells = new Map<string, Set<MutableCluster>>();
  const addToCell = (cluster: MutableCluster) => {
    cluster.cellKey = cellOf(cluster.x, cluster.y);
    let members = cells.get(cluster.cellKey);
    if (!members) cells.set(cluster.cellKey, members = new Set());
    members.add(cluster);
  };
  const removeFromCell = (cluster: MutableCluster) => cells.get(cluster.cellKey)?.delete(cluster);
  const nearestOther = (cluster: MutableCluster): MutableCluster | null => {
    const cellX = Math.floor(cluster.x / mergeDistancePx);
    const cellY = Math.floor(cluster.y / mergeDistancePx);
    let nearest: MutableCluster | null = null;
    let nearestDistance = mergeDistancePx;
    for (let offsetX = -1; offsetX <= 1; offsetX += 1) {
      for (let offsetY = -1; offsetY <= 1; offsetY += 1) {
        for (const candidate of cells.get(`${cellX + offsetX},${cellY + offsetY}`) ?? []) {
          if (candidate === cluster) continue;
          const distance = Math.hypot(candidate.x - cluster.x, candidate.y - cluster.y);
          if (distance < nearestDistance) {
            nearest = candidate;
            nearestDistance = distance;
          }
        }
      }
    }
    return nearest;
  };
  const absorb = (into: MutableCluster, from: MutableCluster) => {
    removeFromCell(into);
    removeFromCell(from);
    const intoCount = into.pinIndices.length;
    const fromCount = from.pinIndices.length;
    into.x = (into.x * intoCount + from.x * fromCount) / (intoCount + fromCount);
    into.y = (into.y * intoCount + from.y * fromCount) / (intoCount + fromCount);
    into.pinIndices.push(...from.pinIndices);
    from.merged = true;
    addToCell(into);
  };

  const clusters: MutableCluster[] = positions.map((position) => ({
    x: position.x, y: position.y, pinIndices: [position.pinIndex], cellKey: '', merged: false,
  }));
  clusters.forEach(addToCell);

  let mergedThisPass = true;
  while (mergedThisPass) {
    mergedThisPass = false;
    for (const cluster of clusters) {
      if (cluster.merged) continue;
      let neighbour = nearestOther(cluster);
      while (neighbour) {
        absorb(cluster, neighbour);
        mergedThisPass = true;
        neighbour = nearestOther(cluster);
      }
    }
  }

  return clusters
    .filter((cluster) => !cluster.merged)
    .map((cluster) => ({ x: cluster.x, y: cluster.y, pinIndices: [...cluster.pinIndices].sort((a, b) => a - b) }))
    .sort((first, second) => first.pinIndices[0] - second.pinIndices[0]);
}

/** The cluster whose centroid is nearest `point` within `radiusPx`, or null. */
export function findClusterAtPoint(
  clusters: PinCluster[],
  point: { x: number; y: number },
  radiusPx: number,
): PinCluster | null {
  let nearest: PinCluster | null = null;
  let nearestDistance = radiusPx;
  for (const cluster of clusters) {
    const distance = Math.hypot(cluster.x - point.x, cluster.y - point.y);
    if (distance <= nearestDistance) {
      nearest = cluster;
      nearestDistance = distance;
    }
  }
  return nearest;
}
