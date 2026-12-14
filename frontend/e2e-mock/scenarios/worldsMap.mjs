// Worlds map: one toolbar row, a near full-width map on phones, 12 px pins with numbered groups,
// a group tap that frames its pins and filters the list, coincident pins chosen by title, and a
// real two-finger pinch (CDP touch events) that zooms without opening anything.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const BOOK_NAME = 'House Notes';
const PIN_DOT_DIAMETER_PIXELS = 12;
const PIN_DOT_TOLERANCE_PIXELS = 1;
const SAME_ROW_TOLERANCE_PIXELS = 6;
// Phone map gutter, 12 px each side.
const PHONE_MAP_HORIZONTAL_CHROME_PIXELS = 24;
const PINCH_START_SPREAD_PIXELS = 40;
const PINCH_END_SPREAD_PIXELS = 160;
const PINCH_MOVE_STEPS = 8;

const zoomLevelOf = (text) => Number.parseFloat(text.replace('×', ''));

export default {
  name: 'worlds-map',
  description: 'Worlds: toolbar row, pin size, pin groups and list filter, pinch zoom, world picker',
  async run(context) {
    const { page, shot, step, check, settle, isPhone, navigate, expectViewRendered } = context;
    const stage = () => page.locator('.wv-stage');
    const zoomLevel = async () => zoomLevelOf(await page.locator('.wv-zoom-level').innerText());
    const pinListHeading = () => page.locator('.wv-pin-list h3');
    const tapCenterOf = async (locator) => {
      const box = await locator.boundingBox();
      const point = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
      if (isPhone) await page.touchscreen.tap(point.x, point.y);
      else await page.mouse.click(point.x, point.y);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    };
    const largestGroupMarker = async () => {
      const labels = await page.locator('.wv-pin-mark--group').evaluateAll((marks) => marks.map((mark) => mark.getAttribute('aria-label')));
      const counts = labels.map((label) => Number.parseInt(label.replace(/\D+/g, ''), 10));
      const largest = Math.max(...counts);
      return { count: largest, // Ties go to the last marker: markers follow their smallest pin index, and pin 0 is the
      // coincident Denver pair, which filters without zooming.
      marker: page.getByRole('button', { name: `Choose from ${largest} pins`, exact: true }).last() };
    };

    await context.openBookFromPicker(BOOK_NAME);

    await step('earth-layout', async () => {
      await navigate('Worlds');
      await expectViewRendered('Worlds map', stage());
      await page.locator('.wv-pin-mark').first().waitFor();
      await shot('10-earth');

      const rowTops = await page.locator('.wv-action-row > :is(.overflow-menu, .btn):visible')
        .evaluateAll((controls) => controls.map((control) => control.getBoundingClientRect().top));
      check('toolbar: picker, Grid and New world share one row',
        Math.max(...rowTops) - Math.min(...rowTops) <= SAME_ROW_TOLERANCE_PIXELS, `tops ${rowTops.join(', ')}`);

      if (isPhone) {
        const viewportWidth = page.viewportSize().width;
        const stageWidth = (await stage().boundingBox()).width;
        check('map: spans the phone width less 12 px gutters',
          stageWidth >= viewportWidth - PHONE_MAP_HORIZONTAL_CHROME_PIXELS, `${stageWidth} of ${viewportWidth}`);
      }

      const dotWidth = (await page.locator('.wv-pin-mark:not(.wv-pin-mark--group) .wv-pin-dot').first().boundingBox()).width;
      check('pins: visible dot is 12 px', Math.abs(dotWidth - PIN_DOT_DIAMETER_PIXELS) <= PIN_DOT_TOLERANCE_PIXELS, `${dotWidth} px`);
      check('list: shows every pin', (await pinListHeading().innerText()).replace(/\s+/g, ' ') === 'Pins 10');
      check('zoom: hint at 1×', await page.locator('.wv-zoom-hint').count() === 1);
    });

    await step('group-tap-frames-and-filters', async () => {
      const { count, marker } = await largestGroupMarker();
      // The desktop map is wide enough to separate all but the closest pins.
      if (isPhone) check('pins: crowded North America is grouped', count >= 3, `largest group ${count}`);
      await tapCenterOf(marker);
      check('group tap: zoomed in', await zoomLevel() > 1);
      check('group tap: list filtered to the group',
        (await pinListHeading().innerText()).replace(/\s+/g, ' ') === `Pins here ${count}`);
      check('group tap: Reset view replaces the hint', await page.getByRole('button', { name: /Reset view/ }).count() === 1);
      check('group tap: no note opened', await stage().count() === 1);
      await shot('20-group-framed');
    });

    await step('coincident-pins-by-title', async () => {
      await page.getByRole('button', { name: /Reset view/ }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      // The first group marker always holds pin 0 (Denver); keep tapping it until only the two
      // Denver notes, which no zoom can separate, are left.
      for (let attempt = 0; attempt < 4; attempt += 1) {
        const denverGroup = page.locator('.wv-pin-mark--group').first();
        const label = await denverGroup.getAttribute('aria-label');
        await tapCenterOf(denverGroup);
        if (label === 'Choose from 2 pins') break;
      }
      const listText = await page.locator('.wv-pin-list').innerText();
      check('coincident: both Denver titles listed',
        listText.includes('Denver field notes') && listText.includes('Union Station sketches'), listText);
      check('coincident: list holds just those two',
        (await pinListHeading().innerText()).replace(/\s+/g, ' ') === 'Pins here 2');
      await shot('30-coincident');

      const zoomBeforeAllPins = await zoomLevel();
      await page.getByRole('button', { name: 'All pins' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      check('All pins: list restored, zoom kept',
        (await pinListHeading().innerText()).replace(/\s+/g, ' ') === 'Pins 10' && await zoomLevel() === zoomBeforeAllPins);

      // On desktop the pair is reached at 1×, where there is no view to reset.
      if (zoomBeforeAllPins > 1) {
        await page.getByRole('button', { name: /Reset view/ }).click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      }
      check('Reset view: back to 1×', await zoomLevel() === 1);
    });

    if (isPhone) {
      await step('pinch-zooms-without-opening', async () => {
        const box = await stage().boundingBox();
        const center = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
        const touchesAt = (spread) => [
          { x: center.x - spread / 2, y: center.y, id: 1 },
          { x: center.x + spread / 2, y: center.y, id: 2 },
        ];
        const session = await page.context().newCDPSession(page);
        await session.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: touchesAt(PINCH_START_SPREAD_PIXELS) });
        for (let moveStep = 1; moveStep <= PINCH_MOVE_STEPS; moveStep += 1) {
          const spread = PINCH_START_SPREAD_PIXELS
            + (PINCH_END_SPREAD_PIXELS - PINCH_START_SPREAD_PIXELS) * moveStep / PINCH_MOVE_STEPS;
          await session.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: touchesAt(spread) });
        }
        await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);

        const zoom = await zoomLevel();
        check('pinch: zoomed in about 4×', zoom >= 3 && zoom <= 5, `${zoom}×`);
        check('pinch: no temporary pin', await page.getByRole('dialog', { name: 'Map location' }).count() === 0);
        check('pinch: still on the map', await stage().count() === 1);
        await shot('40-pinched');
        await page.getByRole('button', { name: /Reset view/ }).click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      });
    }

    await step('world-picker', async () => {
      await page.locator('.wv-world-picker').click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('50-picker');
      await page.getByRole('menuitemradio', { name: 'Gallery floor plan' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterNavigation);
      check('picker: switched world', (await page.locator('.wv-world-picker-name').innerText()) === 'Gallery floor plan');
      check('picker: custom world has a management menu',
        await page.getByRole('button', { name: 'Manage Gallery floor plan' }).count() === 1);
      await shot('60-gallery');
    });
  },
};
