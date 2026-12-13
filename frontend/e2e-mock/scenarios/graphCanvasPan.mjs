// Graph canvas pan: a 100 px mouse drag moves a node 100 px on both axes. The canvas fits its
// viewBox uniformly, so on the letterboxed A03s canvas a pan that scaled each axis by the element
// box drifted vertically. The node's on-screen centre is read from its rendered dot, so the check
// sees what the user sees, not the SVG attributes.
const BOOK_NAME = 'Sound localization';
const PAN_DISTANCE_PIXELS = 100;
const PAN_TOLERANCE_PIXELS = 2;
// Intermediate pointer moves, so the drag runs through real pointermove events.
const PAN_MOVE_STEPS = 10;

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
  },
};
