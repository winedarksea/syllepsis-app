// Graph canvas pan: a 100 px mouse drag moves a node 100 px on both axes. The canvas fits its
// viewBox uniformly, so on the letterboxed A03s canvas a pan that scaled each axis by the element
// box drifted vertically. The node's on-screen centre is read from its rendered dot, so the check
// sees what the user sees, not the SVG attributes. The similarity lines are on a canvas under the
// SVG; it must cover the SVG's box exactly, or its lines would miss the notes.
const BOOK_NAME = 'Sound localization';
const PAN_DISTANCE_PIXELS = 100;
const PAN_TOLERANCE_PIXELS = 2;
// Intermediate pointer moves, so the drag runs through real pointermove events.
const PAN_MOVE_STEPS = 10;
/** The canvas's backing store stops growing past this many device px per CSS px (similarityLineDrawing). */
const MAX_CANVAS_PIXEL_RATIO = 2;

export default {
  name: 'graph-canvas-pan',
  description: 'Graph canvas: a 100 px drag pans a node 100 px on both axes',
  async run(context) {
    const { page, shot, step, check, settle, navigate, expectViewRendered } = context;
    const canvasSvg = () => page.locator('.gv-canvas svg.gv-svg');
    const firstNodeDot = () => page.locator('.gv-svg .gv-nodes .gv-node .gv-node-dot').first();

    const nodeScreenCenter = () => firstNodeDot().evaluate((dot) => {
      const rect = dot.getBoundingClientRect();
      return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
    });

    await context.openBookFromPicker(BOOK_NAME);

    await step('pan-node-100px-both-axes', async () => {
      await navigate('Graph');
      await expectViewRendered('Graph canvas', canvasSvg());
      const canvasBox = await canvasSvg().boundingBox();
      const dragStart = { x: canvasBox.x + canvasBox.width / 2, y: canvasBox.y + canvasBox.height / 2 };
      const before = await nodeScreenCenter();

      await page.mouse.move(dragStart.x, dragStart.y);
      await page.mouse.down();
      await page.mouse.move(
        dragStart.x + PAN_DISTANCE_PIXELS,
        dragStart.y + PAN_DISTANCE_PIXELS,
        { steps: PAN_MOVE_STEPS },
      );
      await page.mouse.up();
      await settle();

      const after = await nodeScreenCenter();
      const horizontalMovePixels = after.x - before.x;
      const verticalMovePixels = after.y - before.y;
      check('pan: node moved 100 px horizontally',
        Math.abs(horizontalMovePixels - PAN_DISTANCE_PIXELS) <= PAN_TOLERANCE_PIXELS,
        `moved ${horizontalMovePixels.toFixed(2)} px`);
      check('pan: node moved 100 px vertically',
        Math.abs(verticalMovePixels - PAN_DISTANCE_PIXELS) <= PAN_TOLERANCE_PIXELS,
        `moved ${verticalMovePixels.toFixed(2)} px`);
      await shot('10-panned');
    });

    await step('similarity-canvas-under-svg', async () => {
      const layers = await page.evaluate(() => {
        const box = (element) => {
          const rect = element.getBoundingClientRect();
          return { left: rect.left, top: rect.top, width: rect.width, height: rect.height };
        };
        const canvas = document.querySelector('.gv-canvas .gv-similarity-canvas');
        const underlay = document.querySelector('.gv-canvas .gv-underlay-svg');
        const marks = document.querySelector('.gv-canvas svg.gv-svg');
        return {
          canvas: box(canvas), underlay: box(underlay), marks: box(marks),
          backing: { width: canvas.width, height: canvas.height },
          pixelRatio: window.devicePixelRatio,
          sameViewBox: underlay.getAttribute('viewBox') === marks.getAttribute('viewBox'),
        };
      });
      const sameBox = (a, b) => ['left', 'top', 'width', 'height'].every((key) => Math.abs(a[key] - b[key]) < 0.5);
      check('layers: the canvas covers the SVG exactly', sameBox(layers.canvas, layers.marks), JSON.stringify(layers));
      check('layers: the cluster regions share the SVG box and viewBox',
        sameBox(layers.underlay, layers.marks) && layers.sameViewBox, JSON.stringify(layers));
      const expectedBackingWidth = Math.round(layers.marks.width * Math.min(MAX_CANVAS_PIXEL_RATIO, layers.pixelRatio));
      check('layers: the canvas backing store follows the capped pixel ratio',
        layers.backing.width === expectedBackingWidth, `${layers.backing.width} vs ${expectedBackingWidth}`);
    });
  },
};
