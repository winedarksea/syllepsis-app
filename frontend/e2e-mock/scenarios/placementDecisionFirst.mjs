// Place in book, decision first (plan E2E scenario 3): with a suggested anchor the dialog opens on
// the preview with no text field focused (so no soft keyboard), and with the keyboard up the
// preview strip and the actions still sit inside the visible viewport. "Change location" opens
// the picker and focuses its filter; a tap folds back to the preview; Back cancels unplaced.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';
import { hideSoftKeyboard, simulateSoftKeyboard } from '../runner/softKeyboard.mjs';

// Roughly the A03s Gboard height at font scale 1.15 (as in viewportDialogsMenus).
const SIMULATED_KEYBOARD_HEIGHT = 280;
// Sub-pixel rounding between bounding boxes and the viewport size.
const LAYOUT_TOLERANCE_PIXELS = 1;
// Place buttons tried before giving up on finding a row that carries a suggested anchor.
const MAX_ROWS_TRIED_FOR_SUGGESTION = 6;
const BACK_DISPATCHED = 'back dispatched';

function withinVisibleBand(box, visibleBottom) {
  return !!box && box.y >= -LAYOUT_TOLERANCE_PIXELS && box.y + box.height <= visibleBottom + LAYOUT_TOLERANCE_PIXELS;
}

/** `inner` is not cut off by the scrolling `outer` (the dialog body clips what it scrolls past). */
function withinBox(inner, outer) {
  return !!inner && !!outer && inner.y >= outer.y - LAYOUT_TOLERANCE_PIXELS
    && inner.y + inner.height <= outer.y + outer.height + LAYOUT_TOLERANCE_PIXELS;
}

export default {
  name: 'placement-decision-first',
  description: 'Place in book leads with the preview, no keyboard on open, fits above the keyboard, Back cancels',
  androidWebView: true,
  async run(context) {
    const { page, shot, step, check, settle, isPhone, triggerAndroidBack } = context;
    const viewport = page.viewportSize();
    const dialog = () => page.getByRole('dialog');
    const changeLocation = () => dialog().getByRole('button', { name: 'Change location' });
    const filterBox = () => dialog().getByRole('combobox', { name: 'After which note' });
    const actionButtons = () => dialog().locator('.dialog-actions button');
    await context.openBookFromPicker('House Notes');

    const scopeButton = page.getByRole('button', { name: /^Showing:/ }).first();
    await context.expectViewRendered('Notebox', scopeButton);
    await scopeButton.click();
    await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    await page.getByRole('menuitemradio', { name: 'To place' }).click();
    await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
    const rowsBefore = await page.locator('.list-row').count();

    const checkPreviewAndActionsVisible = async (label, visibleBottom) => {
      const previewBox = await dialog().locator('.placement-preview').boundingBox();
      const bodyBox = await dialog().locator('.dialog-body').boundingBox();
      check(`${label}: preview strip inside the visible viewport`, withinVisibleBand(previewBox, visibleBottom),
        JSON.stringify({ previewBox, visibleBottom }));
      check(`${label}: preview strip not cut off by the dialog body`, withinBox(previewBox, bodyBox),
        JSON.stringify({ previewBox, bodyBox }));
      const buttonCount = await actionButtons().count();
      for (let index = 0; index < buttonCount; index += 1) {
        const buttonBox = await actionButtons().nth(index).boundingBox();
        check(`${label}: action ${index + 1} inside the visible viewport`, withinVisibleBand(buttonBox, visibleBottom),
          JSON.stringify({ buttonBox, visibleBottom }));
      }
    };

    await step('open-with-suggestion', async () => {
      let opened = false;
      const placeButtons = page.locator('.notebox-row__place');
      const tryCount = Math.min(await placeButtons.count(), MAX_ROWS_TRIED_FOR_SUGGESTION);
      for (let index = 0; index < tryCount && !opened; index += 1) {
        await placeButtons.nth(index).click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
        if (await changeLocation().count() > 0) opened = true;
        else await dialog().getByRole('button', { name: 'Cancel' }).click();
      }
      check('open: a row with a suggested anchor opens on the preview', opened);
      if (!opened) return;
      await shot('placement-preview-first');
      const focus = await page.evaluate(() => ({
        tag: document.activeElement?.tagName ?? '',
        typing: !!document.activeElement?.matches('input, textarea, select, [contenteditable="true"]'),
      }));
      check('open: the heading has focus', focus.tag === 'H2', focus.tag);
      check('open: no text field focused, so no keyboard', !focus.typing);
      check('open: picker folded away', await filterBox().count() === 0);
      check('open: preview names a neighbour', /In |Not under a heading/.test(await dialog().locator('.placement-preview').innerText()));
      await checkPreviewAndActionsVisible('open', viewport.height);
    });

    await step('keyboard-up-preview', async () => {
      await simulateSoftKeyboard(page, SIMULATED_KEYBOARD_HEIGHT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('placement-keyboard-preview');
      await checkPreviewAndActionsVisible('keyboard', viewport.height - SIMULATED_KEYBOARD_HEIGHT);
      await hideSoftKeyboard(page);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    });

    await step('change-location', async () => {
      await changeLocation().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      check('change: filter shown', await filterBox().count() === 1);
      check('change: filter focused', await filterBox().evaluate((input) => input === document.activeElement));
      await simulateSoftKeyboard(page, SIMULATED_KEYBOARD_HEIGHT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('placement-change-location-keyboard');
      const visibleBottom = viewport.height - SIMULATED_KEYBOARD_HEIGHT;
      const filterBoxRect = await filterBox().boundingBox();
      check('change: filter inside the visible viewport', withinVisibleBand(filterBoxRect, visibleBottom)
        && withinBox(filterBoxRect, await dialog().locator('.dialog-body').boundingBox()), JSON.stringify(filterBoxRect));
      const lastActionBox = await actionButtons().last().boundingBox();
      check('change: actions inside the visible viewport', withinVisibleBand(lastActionBox, visibleBottom),
        JSON.stringify({ lastActionBox, visibleBottom }));
      await hideSoftKeyboard(page);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await dialog().getByRole('listbox', { name: 'Notes to place after' }).getByRole('option').nth(1).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPreviewRefresh);
      check('change: a tap folds back to the preview', await filterBox().count() === 0 && await changeLocation().count() === 1);
      await shot('placement-after-pick');
    });

    await step('back-cancels', async () => {
      if (isPhone) {
        const outcome = await triggerAndroidBack();
        check('back: reached the app', outcome === BACK_DISPATCHED, outcome);
      } else {
        await page.keyboard.press('Escape');
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      }
      check('back: dialog cancelled', await dialog().count() === 0);
      check('back: nothing was placed', await page.locator('.list-row').count() === rowsBefore);
    });
  },
};
