// Viewport-aware overlays (D1): a row menu at the bottom of a scrolled list flips above its trigger
// and stays on screen; the Notebox Filters dialog is a bottom sheet on phones; with the soft
// keyboard up, the sheet and its Done button sit above the keyboard.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';
import { hideSoftKeyboard, simulateSoftKeyboard } from '../runner/softKeyboard.mjs';

// Matches Dialog.css's sheet breakpoint.
const SHEET_MAX_VIEWPORT_WIDTH = 640;
// Roughly the A03s Gboard height at font scale 1.15.
const SIMULATED_KEYBOARD_HEIGHT = 280;
// Sub-pixel rounding between bounding boxes and the viewport size.
const LAYOUT_TOLERANCE_PIXELS = 1;

function insideViewport(box, viewport) {
  return box.y >= -LAYOUT_TOLERANCE_PIXELS && box.x >= -LAYOUT_TOLERANCE_PIXELS
    && box.y + box.height <= viewport.height + LAYOUT_TOLERANCE_PIXELS
    && box.x + box.width <= viewport.width + LAYOUT_TOLERANCE_PIXELS;
}

export default {
  name: 'viewport-dialogs-menus',
  description: 'Row menu flips near the bottom, Filters is a phone sheet, sheet stays above the keyboard',
  async run({ page, shot, step, check, settle, expectViewRendered, openBookFromPicker }) {
    await openBookFromPicker('House Notes');
    const viewport = page.viewportSize();
    const sheetLayout = viewport.width <= SHEET_MAX_VIEWPORT_WIDTH;

    await step('row-menu-near-bottom', async () => {
      const lastMenuTrigger = page.locator('.notebox-row__menu-trigger').last();
      await expectViewRendered('Notebox', lastMenuTrigger);
      await lastMenuTrigger.scrollIntoViewIfNeeded();
      // Push the trigger as low as the list allows, so the menu has no room below.
      await lastMenuTrigger.evaluate((trigger) => trigger.scrollIntoView({ block: 'end' }));
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      const triggerBox = await lastMenuTrigger.boundingBox();
      await lastMenuTrigger.click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const menuBox = await page.getByRole('menu').boundingBox();
      await shot('row-menu-near-bottom');
      check('row menu: inside the viewport', insideViewport(menuBox, viewport), JSON.stringify({ menuBox, viewport }));
      const roomBelowTrigger = viewport.height - (triggerBox.y + triggerBox.height);
      if (roomBelowTrigger < menuBox.height) {
        check('row menu: flipped above its trigger', menuBox.y + menuBox.height <= triggerBox.y + LAYOUT_TOLERANCE_PIXELS,
          JSON.stringify({ menuBox, triggerBox }));
      }
      await page.keyboard.press('Escape');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    });

    await step('filters-sheet', async () => {
      await page.getByRole('button', { name: /^Filters/ }).first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const panel = page.getByRole('dialog', { name: 'Filters' });
      const panelBox = await panel.boundingBox();
      await shot('filters-sheet');
      check('filters: panel inside the viewport', insideViewport(panelBox, viewport), JSON.stringify({ panelBox, viewport }));
      if (sheetLayout) {
        check('filters: docked to the bottom edge', Math.abs(panelBox.y + panelBox.height - viewport.height) <= LAYOUT_TOLERANCE_PIXELS,
          JSON.stringify(panelBox));
        check('filters: full width', Math.abs(panelBox.width - viewport.width) <= LAYOUT_TOLERANCE_PIXELS, JSON.stringify(panelBox));
      }
    });

    await step('sheet-above-keyboard', async () => {
      await simulateSoftKeyboard(page, SIMULATED_KEYBOARD_HEIGHT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const visibleBottom = viewport.height - SIMULATED_KEYBOARD_HEIGHT;
      const panelBox = await page.getByRole('dialog', { name: 'Filters' }).boundingBox();
      const doneBox = await page.getByRole('dialog', { name: 'Filters' }).getByRole('button', { name: 'Done' }).boundingBox();
      await shot('filters-keyboard-open');
      check('keyboard: backdrop marked keyboard-open', await page.locator('.dialog-backdrop--keyboard-open').count() === 1);
      check('keyboard: panel ends above the keyboard', panelBox.y + panelBox.height <= visibleBottom + LAYOUT_TOLERANCE_PIXELS,
        JSON.stringify({ panelBox, visibleBottom }));
      check('keyboard: Done stays visible', doneBox.y >= 0 && doneBox.y + doneBox.height <= visibleBottom + LAYOUT_TOLERANCE_PIXELS,
        JSON.stringify({ doneBox, visibleBottom }));
      await hideSoftKeyboard(page);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      check('keyboard closed: keyboard-open mark removed', await page.locator('.dialog-backdrop--keyboard-open').count() === 0);
      await page.keyboard.press('Escape');
    });
  },
};
