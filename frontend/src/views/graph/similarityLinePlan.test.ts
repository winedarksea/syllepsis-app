import { describe, expect, it } from 'vitest';
import {
  describeSimilarityLineBatches, planSimilarityLineBatches, SIMILARITY_LINE_STYLE, similarityLineOpacity,
  type SimilarityLineBatch,
} from './similarityLinePlan';

const POINTS = new Map(['a', 'b', 'c', 'd'].map((id, index) => [id, { x: index * 10, y: index * 20 }]));
const SEMANTIC = [['a', 'b'], ['b', 'c'], ['c', 'd']].map(([source, target]) => ({ source, target, similarity: 0.5 }));
const NOTHING_SELECTED = { nodeId: null, clusterMemberIds: new Set<string>() };

const select = (nodeId: string | null, memberIds: string[] = []) => ({ nodeId, clusterMemberIds: new Set(memberIds) });

/** Each line's [x1, y1] start, keyed to its batch's opacity and dash. */
function linesByStart(batches: readonly SimilarityLineBatch[]) {
  const lines = new Map<string, { opacity: number; dashed: boolean }>();
  for (const batch of batches) {
    for (let index = 0; index < batch.segments.length; index += 4) {
      lines.set(`${batch.segments[index]},${batch.segments[index + 1]}`, { opacity: batch.opacity, dashed: batch.dashed });
    }
  }
  return lines;
}

const lineFrom = (batches: readonly SimilarityLineBatch[], id: string) => {
  const point = POINTS.get(id)!;
  return linesByStart(batches).get(`${point.x},${point.y}`)!;
};

describe('planSimilarityLineBatches', () => {
  it('draws every line alike, dashed, with nothing selected in a small book', () => {
    const batches = planSimilarityLineBatches(SEMANTIC, POINTS, NOTHING_SELECTED);
    expect(batches).toHaveLength(1);
    expect(batches[0].dashed).toBe(true);
    expect([...batches[0].segments]).toEqual([0, 0, 10, 20, 10, 20, 20, 40, 20, 40, 30, 60]);
  });

  it('dims lines that do not touch the selected note, cluster mates’ included', () => {
    const batches = planSimilarityLineBatches(SEMANTIC, POINTS, select('a', ['a', 'b', 'c']));
    const touching = lineFrom(batches, 'a');
    const betweenMates = lineFrom(batches, 'b');
    const outside = lineFrom(batches, 'c');
    expect(touching.opacity).toBeGreaterThan(betweenMates.opacity);
    expect(betweenMates.opacity).toBe(outside.opacity);
  });

  it('keeps the lines inside a cluster selected on its own', () => {
    const batches = planSimilarityLineBatches(SEMANTIC, POINTS, select(null, ['a', 'b', 'c']));
    expect(lineFrom(batches, 'a').opacity).toBe(lineFrom(batches, 'b').opacity);
    expect(lineFrom(batches, 'a').opacity).toBeGreaterThan(lineFrom(batches, 'c').opacity);
  });

  it('dashes only the lines that explain the selection in a large book', () => {
    const count = SIMILARITY_LINE_STYLE.dashedLineLimit + 1;
    const points = new Map(Array.from({ length: count + 1 }, (_, index) => [`n${index}`, { x: index, y: 0 }]));
    const edges = Array.from({ length: count }, (_, index) => ({ source: `n${index}`, target: `n${index + 1}`, similarity: 0.5 }));
    expect(planSimilarityLineBatches(edges, points, NOTHING_SELECTED).some((batch) => batch.dashed)).toBe(false);
    const selected = planSimilarityLineBatches(edges, points, select('n0'));
    const dashedLineCount = selected.filter((batch) => batch.dashed).reduce((sum, batch) => sum + batch.segments.length / 4, 0);
    expect(dashedLineCount).toBe(1);
    // The emphasised lines draw last, over the texture.
    expect(selected.at(-1)!.dashed).toBe(true);
  });

  it('rounds opacities into shared batches within one step of the exact value', () => {
    const edges = Array.from({ length: 100 }, (_, index) => ({ source: 'a', target: 'b', similarity: index / 100 }));
    const batches = planSimilarityLineBatches(edges, POINTS, NOTHING_SELECTED);
    expect(batches.length).toBeLessThan(edges.length / 4);
    expect(batches.reduce((sum, batch) => sum + batch.segments.length / 4, 0)).toBe(edges.length);
    const exact = similarityLineOpacity(1, false, false);
    expect(Math.abs(batches.at(-1)!.opacity - similarityLineOpacity(0.99, false, false))).toBeLessThanOrEqual(SIMILARITY_LINE_STYLE.opacityBucketStep / 2);
    expect(batches.every((batch) => batch.opacity > 0 && batch.opacity <= exact)).toBe(true);
  });

  it('skips lines whose ends have no position', () => {
    const batches = planSimilarityLineBatches([...SEMANTIC, { source: 'a', target: 'gone', similarity: 0.9 }], POINTS, NOTHING_SELECTED);
    expect(linesByStart(batches).size).toBe(SEMANTIC.length);
  });

  it('describes the plan for end-to-end checks', () => {
    const batches = planSimilarityLineBatches(SEMANTIC, POINTS, select('a'));
    expect(describeSimilarityLineBatches(batches)).toMatch(/^[\d.]+:dashed:2 [\d.]+:dashed:1$/);
  });
});
