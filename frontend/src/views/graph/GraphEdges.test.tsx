import { cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { GraphEdges } from './GraphEdges';

afterEach(cleanup);

const POINTS = new Map(['a', 'b', 'c', 'd'].map((id, index) => [id, { x: index, y: index }]));
const SEMANTIC = [['a', 'b'], ['b', 'c'], ['c', 'd']].map(([source, target]) => ({ source, target, similarity: 0.5 }));
const PRIOR = [['a', 'b'], ['c', 'd']].map(([source, target]) => ({ source, target }));
const NO_MEMBERS: ReadonlySet<string> = new Set();

function opacities(selectedNodeId: string | null, memberIds: string[]) {
  const { container } = render(
    <svg>
      <GraphEdges
        semanticEdges={SEMANTIC} priorEdges={[{ source: 'c', target: 'd' }]} linkEdges={[]} pointsById={POINTS} woven={false}
        selectedNodeId={selectedNodeId} selectedClusterMemberIds={new Set(memberIds)}
      />
    </svg>,
  );
  const lines = [...container.querySelectorAll<SVGLineElement>('.gv-semantic-edges line')];
  return { semantic: lines.map((line) => Number(line.style.strokeOpacity)), priorDimmed: container.querySelector('.gv-prior-edge--dimmed') !== null };
}

const linkOpacities = (container: HTMLElement) => (
  [...container.querySelectorAll<SVGLineElement>('.gv-link-edge')].map((line) => Number(line.style.strokeOpacity))
);

describe('GraphEdges', () => {
  it('draws every edge alike with nothing selected', () => {
    const { semantic, priorDimmed } = opacities(null, []);
    expect(new Set(semantic).size).toBe(1);
    expect(priorDimmed).toBe(false);
  });

  it('dims edges that do not touch the selected note, cluster mates’ included', () => {
    const { semantic: [touching, betweenMates, outside], priorDimmed } = opacities('a', ['a', 'b', 'c']);
    expect(touching).toBeGreaterThan(betweenMates);
    expect(betweenMates).toBe(outside);
    expect(priorDimmed).toBe(true);
  });

  it('keeps the edges inside a cluster selected on its own', () => {
    const { semantic: [inside, alsoInside, leaving] } = opacities(null, ['a', 'b', 'c']);
    expect(inside).toBe(alsoInside);
    expect(inside).toBeGreaterThan(leaving);
  });

  it('draws links over the rest, dimmed away from the selection', () => {
    const { container } = render(
      <svg>
        <GraphEdges
          semanticEdges={SEMANTIC} priorEdges={[]} linkEdges={PRIOR} pointsById={POINTS} woven={false}
          selectedNodeId="a" selectedClusterMemberIds={NO_MEMBERS}
        />
      </svg>,
    );
    const [touching, elsewhere] = linkOpacities(container);
    expect(touching).toBeGreaterThan(elsewhere);
    expect(container.querySelectorAll('.gv-semantic-edge--dashed')).toHaveLength(SEMANTIC.length);
  });

  it('fades the links of a densely linked book, except those that explain the selection', () => {
    const points = new Map(Array.from({ length: 1000 }, (_, index) => [`n${index}`, { x: index, y: index }]));
    const manyLinks = Array.from({ length: 999 }, (_, index) => ({ source: `n${index}`, target: `n${index + 1}` }));
    const firstLinkOpacity = (linkEdges: typeof manyLinks, selectedNodeId: string | null) => {
      const { container } = render(
        <svg>
          <GraphEdges
            semanticEdges={[]} priorEdges={[]} linkEdges={linkEdges} pointsById={points} woven={false}
            selectedNodeId={selectedNodeId} selectedClusterMemberIds={NO_MEMBERS}
          />
        </svg>,
      );
      return linkOpacities(container)[0];
    };
    const fullStrength = firstLinkOpacity(manyLinks.slice(0, 1), null);
    expect(firstLinkOpacity(manyLinks, null)).toBeLessThan(fullStrength / 2);
    expect(firstLinkOpacity(manyLinks, 'n0')).toBe(fullStrength);
  });

  it('follows a changed selection and theme, with casing only under undimmed woven lines', () => {
    const edges = (selectedNodeId: string | null, woven: boolean) => (
      <svg>
        <GraphEdges
          semanticEdges={SEMANTIC} priorEdges={PRIOR} linkEdges={[]} pointsById={POINTS} woven={woven}
          selectedNodeId={selectedNodeId} selectedClusterMemberIds={NO_MEMBERS}
        />
      </svg>
    );
    const { container, rerender } = render(edges(null, true));
    const drawn = () => ({
      casings: [...container.querySelectorAll('.gv-edge-casing')].map((line) => line.getAttribute('x1')),
      dimmed: [...container.querySelectorAll('.gv-prior-edge--dimmed')].map((line) => line.getAttribute('x1')),
    });
    expect(drawn()).toEqual({ casings: ['0', '2'], dimmed: [] });
    rerender(edges('a', true));
    expect(drawn()).toEqual({ casings: ['0'], dimmed: ['2'] });
    rerender(edges('d', true));
    expect(drawn()).toEqual({ casings: ['2'], dimmed: ['0'] });
    rerender(edges('d', false));
    expect(drawn()).toEqual({ casings: [], dimmed: ['0'] });
    rerender(edges(null, true));
    expect(drawn()).toEqual({ casings: ['0', '2'], dimmed: [] });
  });
});
