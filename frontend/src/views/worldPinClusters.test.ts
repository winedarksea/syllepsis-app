import { describe, expect, it } from 'vitest';
import { clusterPinsByTouchTarget, findClusterAtPoint } from './worldPinClusters';
import { frameWorldStageBounds } from './worldCameraMath';

const STAGE = { width: 1200, height: 620 };

describe('clusterPinsByTouchTarget', () => {
  it('keeps pins at least one touch target apart separate', () => {
    const clusters = clusterPinsByTouchTarget([
      { pinIndex: 0, x: 0, y: 0 },
      { pinIndex: 1, x: 44, y: 0 },
    ], 44);

    expect(clusters.map((cluster) => cluster.pinIndices)).toEqual([[0], [1]]);
  });

  it('merges pins within a touch target of the growing group and places the group at their centroid', () => {
    const clusters = clusterPinsByTouchTarget([
      { pinIndex: 2, x: 100, y: 100 },
      { pinIndex: 0, x: 125, y: 100 },
      { pinIndex: 1, x: 150, y: 100 },
      { pinIndex: 3, x: 600, y: 300 },
    ], 44);

    expect(clusters).toEqual([
      { x: 125, y: 100, pinIndices: [0, 1, 2] },
      { x: 600, y: 300, pinIndices: [3] },
    ]);
  });

  it('groups coincident pins instead of letting one win the tie', () => {
    const clusters = clusterPinsByTouchTarget([
      { pinIndex: 0, x: 50, y: 50 },
      { pinIndex: 1, x: 50, y: 50 },
    ], 44);

    expect(clusters).toEqual([{ x: 50, y: 50, pinIndices: [0, 1] }]);
    expect(findClusterAtPoint(clusters, { x: 60, y: 55 }, 22)?.pinIndices).toEqual([0, 1]);
  });

  it('leaves no two centroids closer than the merge distance across hash cells', () => {
    const positions = Array.from({ length: 200 }, (_, pinIndex) => ({
      pinIndex,
      x: (pinIndex * 37) % 400,
      y: (pinIndex * 53) % 300,
    }));
    const clusters = clusterPinsByTouchTarget(positions, 44);

    expect(clusters.flatMap((cluster) => cluster.pinIndices).sort((a, b) => a - b))
      .toEqual(positions.map((position) => position.pinIndex));
    for (const [index, first] of clusters.entries()) {
      for (const second of clusters.slice(index + 1)) {
        expect(Math.hypot(first.x - second.x, first.y - second.y)).toBeGreaterThanOrEqual(44);
      }
    }
  });
});

describe('frameWorldStageBounds', () => {
  it('keeps the zoom for coincident points and centres them', () => {
    const camera = frameWorldStageBounds({ x: 0, y: 0, zoom: 3 }, { minX: 600, maxX: 600, minY: 310, maxY: 310 }, STAGE);

    expect(camera).toEqual({ zoom: 3, x: 400, y: 310 - 620 / 6 });
  });

  it('never zooms out to frame a wide group', () => {
    const camera = frameWorldStageBounds({ x: 300, y: 155, zoom: 2 }, { minX: 0, maxX: 1200, minY: 0, maxY: 620 }, STAGE);

    expect(camera.zoom).toBe(2);
  });
});
