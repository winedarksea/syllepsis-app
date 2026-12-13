import { describe, expect, it } from 'vitest';
import { GRAPH_HEIGHT, GRAPH_WIDTH } from './graphGeometry';
import { clientDeltaToSvgUser, clientPointToSvgUser, midpointOf, type SvgViewBox } from './graphPointerMath';
import {
  applyMatrix, meetFitScreenMatrix, meetFitSvgStub, PHONE_GRAPH_CANVAS_RECT,
} from './graph/svgMeetFitTestStubs';

const fullGraphViewBox: SvgViewBox = { x: 0, y: 0, width: GRAPH_WIDTH, height: GRAPH_HEIGHT };

describe('graph pointer math on a letterboxed 384×529 canvas', () => {
  it('maps a client point to the user point the screen CTM draws there', () => {
    const svg = meetFitSvgStub(fullGraphViewBox);
    const matrix = meetFitScreenMatrix(fullGraphViewBox, PHONE_GRAPH_CANVAS_RECT);
    const userPoint = { x: 640, y: 210 };
    const client = applyMatrix(matrix, userPoint);

    const mapped = clientPointToSvgUser(svg, client, fullGraphViewBox);

    expect(mapped.x).toBeCloseTo(userPoint.x);
    expect(mapped.y).toBeCloseTo(userPoint.y);
  });

  it('converts a 100 px drag to the same user distance on both axes', () => {
    const svg = meetFitSvgStub(fullGraphViewBox);
    const uniformScale = PHONE_GRAPH_CANVAS_RECT.width / GRAPH_WIDTH;

    const delta = clientDeltaToSvgUser(svg, { x: 150, y: 200 }, { x: 250, y: 300 }, fullGraphViewBox);

    expect(delta.x).toBeCloseTo(100 / uniformScale);
    expect(delta.y).toBeCloseTo(100 / uniformScale);
  });

  it('falls back to stretching over the element rect only when there is no CTM', () => {
    const svg = {
      getScreenCTM: () => null,
      createSVGPoint: () => ({ x: 0, y: 0 }),
      getBoundingClientRect: () => ({ left: 0, top: 0, width: 200, height: 100 }) as DOMRect,
    } as unknown as SVGSVGElement;

    const mapped = clientPointToSvgUser(svg, { x: 100, y: 50 }, { x: 10, y: 20, width: 400, height: 400 });

    expect(mapped).toEqual({ x: 210, y: 220 });
  });

  it('takes the midpoint of two pointers', () => {
    expect(midpointOf({ x: 10, y: 40 }, { x: 30, y: 80 })).toEqual({ x: 20, y: 60 });
  });
});
