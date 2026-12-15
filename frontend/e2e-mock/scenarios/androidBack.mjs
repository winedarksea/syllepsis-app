// Android system Back on phones (plan E2E scenario 1), pressed through the mocked AppPlugin
// channel the way native delivers it: each press closes exactly one thing. The drawer closes
// and the app stays; Place in book cancels; a peek over a note closes and leaves the note open;
// selection mode clears; Search → Tasks → Back returns to Search with its query; and at the root
// nothing listens, so Back leaves the app.

import { PHONE_PROFILE_NAMES } from '../runner/runOptions.mjs';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const SEARCH_QUERY = 'insulation';
const BACK_DISPATCHED = 'back dispatched';
const APP_EXITED = 'app exited';

export default {
  name: 'android-back',
  description: 'Android Back: drawer, Place in book, peek over a note, selection, view history, exit at the root',
  profiles: PHONE_PROFILE_NAMES,
  androidWebView: true,
  async run(context) {
    const { page, shot, step, check, settle, triggerAndroidBack } = context;
    const drawerOpen = () => page.locator('.workspace.mobile-sidebar-open').count().then((count) => count > 0);
    const dialog = () => page.getByRole('dialog');
    const noteboxScope = () => page.getByRole('button', { name: /^Showing:/ }).first();
    const backListenerCount = () => page.evaluate(() => window.__E2E_MOCK_ANDROID.backListenerCount());
    await context.openBookFromPicker('House Notes');

    await step('root-has-no-listener', async () => {
      await context.expectViewRendered('Notebox', noteboxScope());
      check('root: no back-button listener while nothing can take Back', await backListenerCount() === 0);
    });

    await step('drawer', async () => {
      await context.openDrawer();
      check('drawer: opened', await drawerOpen());
      check('drawer: one listener, however many layers', await backListenerCount() === 1);
      const outcome = await triggerAndroidBack();
      check('drawer: Back reached the app', outcome === BACK_DISPATCHED, outcome);
      check('drawer: Back closed it', !(await drawerOpen()));
      await context.expectViewRendered('Notebox after drawer Back', noteboxScope());
      await shot('drawer-closed');
    });

    await step('place-in-book', async () => {
      await noteboxScope().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await page.getByRole('menuitemradio', { name: 'To place' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      const rowsBefore = await page.locator('.list-row').count();
      await page.locator('.notebox-row__place').first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      check('place: dialog opened', await dialog().isVisible());
      await shot('place-open');
      const outcome = await triggerAndroidBack();
      check('place: Back reached the app', outcome === BACK_DISPATCHED, outcome);
      check('place: Back cancelled the dialog', await dialog().count() === 0);
      check('place: nothing was placed', await page.locator('.list-row').count() === rowsBefore);
    });

    await step('selection', async () => {
      await page.getByRole('button', { name: 'Select', exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await page.locator('.list-row__body').first().click();
      check('select: bar shown', await page.locator('.notebox-selection-bar').count() === 1);
      await triggerAndroidBack();
      check('select: Back cleared selection mode', await page.locator('.notebox-selection-bar').count() === 0);
      await context.expectViewRendered('Notebox after selection Back', noteboxScope());
    });

    // The edge Back gesture first hands the page a touch pointerdown, then pointercancel when the
    // system claims the swipe (seen on the A03s). That touch must not dismiss the menu, or the menu
    // closes and Back then goes to the layer beneath (here: nothing, so the app would leave).
    await step('edge-swipe-over-menu', async () => {
      await noteboxScope().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      check('edge swipe: menu opened', await page.getByRole('menu').count() === 1);
      await page.evaluate(() => {
        const edgeX = window.innerWidth - 2;
        const edgeY = Math.round(window.innerHeight * 0.6);
        const target = document.elementFromPoint(edgeX, edgeY) ?? document.body;
        const touch = { bubbles: true, cancelable: true, pointerType: 'touch', pointerId: 77, clientX: edgeX, clientY: edgeY };
        target.dispatchEvent(new PointerEvent('pointerdown', touch));
        target.dispatchEvent(new PointerEvent('pointercancel', touch));
      });
      check('edge swipe: the cancelled touch left the menu open', await page.getByRole('menu').count() === 1);
      const outcome = await triggerAndroidBack();
      check('edge swipe: Back reached the app', outcome === BACK_DISPATCHED, outcome);
      check('edge swipe: Back closed the menu', await page.getByRole('menu').count() === 0);
      await context.expectViewRendered('Notebox after edge-swipe Back', noteboxScope());
    });

    await step('peek-over-note', async () => {
      await page.locator('.list-row__body').first().click();
      await settle();
      await context.expectViewRendered('Editor', page.locator('.editor-header-more-trigger'));
      const toggle = page.locator('.rc-toggle:visible').first();
      if (!(await page.locator('.rc-card:visible').count()) && await toggle.count()) await toggle.click();
      await page.locator('.rc-card:visible').first().click();
      await dialog().waitFor({ state: 'visible' });
      await shot('peek-open');
      await triggerAndroidBack();
      check('peek: Back closed only the peek', await dialog().count() === 0);
      check('peek: the note stays open beneath', await page.locator('.editor-header-more-trigger:visible').count() === 1);
      await triggerAndroidBack();
      await context.expectViewRendered('Notebox after leaving the note', noteboxScope());
    });

    await step('view-history', async () => {
      await context.runSearch(SEARCH_QUERY);
      await context.navigate('Tasks');
      await context.expectViewRendered('Tasks', context.pageHeaderTitled('Tasks'));
      await triggerAndroidBack();
      await context.expectViewRendered('Search after Back', context.searchInput());
      const restoredQuery = await context.searchInput().inputValue();
      check('history: Back from Tasks returns to Search with its query', restoredQuery === SEARCH_QUERY, restoredQuery);
      await shot('search-restored');
      await triggerAndroidBack();
      await context.expectViewRendered('Notebox after history Back', noteboxScope());
    });

    await step('root-exits', async () => {
      check('root: listener released once history is empty', await backListenerCount() === 0);
      const outcome = await triggerAndroidBack();
      check('root: Back leaves the app', outcome === APP_EXITED, outcome);
      check('root: exit recorded once', (await context.androidEvents()).filter((event) => event === APP_EXITED).length === 1);
    });
  },
};
