import { afterEach, describe, expect, it } from 'vitest';
import { fixedContainingBlockOrigin } from './useAnchoredPopoverPosition';

const TRANSFORMED_ANCHOR_BORDER_WIDTH_PIXELS = 3;
const TRANSFORMED_ANCHOR_BORDER_BOX_LEFT = 50;
const TRANSFORMED_ANCHOR_BORDER_BOX_TOP = 80;

const mountedElements: HTMLElement[] = [];

afterEach(() => {
  for (const element of mountedElements.splice(0)) element.remove();
});

function mountPopoverInside(ancestorStyle: Partial<CSSStyleDeclaration>) {
  const ancestor = document.createElement('div');
  Object.assign(ancestor.style, ancestorStyle);
  const popover = document.createElement('div');
  ancestor.appendChild(popover);
  document.body.appendChild(ancestor);
  mountedElements.push(ancestor);
  return { ancestor, popover };
}

function stubBorderBoxAndBorderWidth(element: HTMLElement, borderBoxLeft: number, borderBoxTop: number, borderWidth: number) {
  element.getBoundingClientRect = () => DOMRect.fromRect({ x: borderBoxLeft, y: borderBoxTop, width: 200, height: 100 });
  Object.defineProperty(element, 'clientLeft', { value: borderWidth, configurable: true });
  Object.defineProperty(element, 'clientTop', { value: borderWidth, configurable: true });
}

describe('fixedContainingBlockOrigin', () => {
  it('measures a transformed ancestor from its padding box, past its border', () => {
    const { ancestor, popover } = mountPopoverInside({ transform: 'translateX(10px)', border: '3px solid black' });
    stubBorderBoxAndBorderWidth(
      ancestor,
      TRANSFORMED_ANCHOR_BORDER_BOX_LEFT,
      TRANSFORMED_ANCHOR_BORDER_BOX_TOP,
      TRANSFORMED_ANCHOR_BORDER_WIDTH_PIXELS,
    );

    expect(fixedContainingBlockOrigin(popover)).toEqual({
      left: TRANSFORMED_ANCHOR_BORDER_BOX_LEFT + TRANSFORMED_ANCHOR_BORDER_WIDTH_PIXELS,
      top: TRANSFORMED_ANCHOR_BORDER_BOX_TOP + TRANSFORMED_ANCHOR_BORDER_WIDTH_PIXELS,
    });
  });

  it('uses the viewport origin when no ancestor establishes a containing block', () => {
    const { ancestor, popover } = mountPopoverInside({});
    stubBorderBoxAndBorderWidth(
      ancestor,
      TRANSFORMED_ANCHOR_BORDER_BOX_LEFT,
      TRANSFORMED_ANCHOR_BORDER_BOX_TOP,
      TRANSFORMED_ANCHOR_BORDER_WIDTH_PIXELS,
    );

    expect(fixedContainingBlockOrigin(popover)).toEqual({ left: 0, top: 0 });
  });
});
