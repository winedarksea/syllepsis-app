// What a scenario's run() receives: the page, screenshot and check recording, and navigation
// helpers that hide desktop/phone differences (drawer vs sidebar, More menu vs header buttons,
// mode menu vs tabs, Graph mode select vs segmented buttons). Selectors live here so a UI change
// is fixed once for every scenario.

import { SETTLE_TIMINGS_MILLISECONDS } from './settleTimings.mjs';
import { VIEWPORT_PROFILES } from './runOptions.mjs';

const SETTLE_AFTER_NAVIGATION_MILLISECONDS = SETTLE_TIMINGS_MILLISECONDS.afterNavigation;
const SETTLE_AFTER_MENU_MILLISECONDS = SETTLE_TIMINGS_MILLISECONDS.afterMenu;
const ERROR_SUMMARY_MAX_CHARS = 220;
// The app has no top-level error boundary, so a render crash unmounts everything under #root.
const APP_ROOT_SELECTOR = '#root';

export function createScenarioContext({ page, shot, profileName, colorScheme }) {
  // Every mobile profile (phone, A03s, small phone) gets the drawer and the phone layouts.
  const isPhone = VIEWPORT_PROFILES[profileName]?.isMobile === true;
  const checkResults = [];
  const settle = (milliseconds = SETTLE_AFTER_NAVIGATION_MILLISECONDS) => page.waitForTimeout(milliseconds);

  const check = (name, passed, detail = '') => {
    checkResults.push({ name, passed: !!passed, detail: String(detail ?? '') });
  };

  /** Runs one named part of a scenario; a throw becomes a failed check plus a screenshot. */
  const step = async (name, body) => {
    try {
      await body();
      check(`step: ${name}`, true);
    } catch (error) {
      check(`step: ${name}`, false, String(error).split('\n')[0].slice(0, ERROR_SUMMARY_MAX_CHARS));
      await shot(`fail-${name}`).catch(() => {});
    }
  };

  /**
   * Asserts a view actually rendered: its marker (a page header title, or a known element) is
   * visible and the app is still mounted. A screenshot alone would pass for a blank or crashed view.
   */
  const expectViewRendered = async (viewName, marker) => {
    let markerVisible = true;
    let detail = '';
    try {
      await marker.first().waitFor({ state: 'visible' });
    } catch (error) {
      markerVisible = false;
      detail = String(error).split('\n')[0].slice(0, ERROR_SUMMARY_MAX_CHARS);
    }
    const appStillMounted = await page.locator(APP_ROOT_SELECTOR).evaluate((root) => root.childElementCount > 0);
    check(`view: ${viewName} rendered`, markerVisible && appStillMounted, appStillMounted ? detail : 'app unmounted (render crash)');
  };

  /** The visible page header title of the current view (PageHeader's h2). */
  const pageHeaderTitled = (title) => page.locator('.page-header-title-text:visible', { hasText: title });

  const openDrawer = async () => {
    if (!isPhone) return;
    const drawerButton = page.locator('button[aria-label="Open navigation"]:visible').first();
    if (await drawerButton.count()) {
      await drawerButton.click();
      await settle(SETTLE_AFTER_MENU_MILLISECONDS);
    }
  };

  const closeDrawer = async () => {
    if (isPhone) await page.keyboard.press('Escape');
  };

  /** Opens a sidebar entry (view or category) by its visible label. */
  const navigate = async (label) => {
    await openDrawer();
    await page.locator('.sidebar').getByText(label, { exact: true }).first().click();
    await settle();
  };

  const openBookFromPicker = async (bookName) => {
    await page.getByText(bookName, { exact: true }).first().click();
    await page.locator('.sidebar').first().waitFor({ state: 'attached' });
    await settle();
  };

  const goBack = async () => {
    await page.getByRole('button', { name: /Back/ }).first().click();
    await settle();
  };

  const openListRow = async (text) => {
    await page.locator('.list-row').filter({ hasText: text }).first().click();
    await settle();
  };

  // `.search-input` is also Workspace's Cmd/Ctrl+K focus target, so it is a stable hook.
  const searchInput = () => page.locator('input.search-input').first();

  const runSearch = async (query) => {
    await navigate('Search');
    await searchInput().fill(query);
    await searchInput().press('Enter');
    await settle();
  };

  /** A search passage's "Open here" button, by the heading it sits under. */
  const searchPassageButton = (heading) => page.getByRole('button', { name: `Open here: ${heading}`, exact: true }).first();

  /** The editor's Find count ("2 of 2"), or null when Find is closed. */
  const editorFindCountText = async () => {
    const count = page.locator('.editor-find-count:visible');
    return (await count.count()) ? (await count.first().innerText()).trim() : null;
  };

  /** Where Read mode's active Find match is: the heading above it and whether it is on screen. */
  const activeFindMatchPlacement = () => page.evaluate(() => {
    const mark = document.querySelector('.note-find-hit.active');
    if (!mark) return null;
    const headingsBefore = [...document.querySelectorAll('main h1, main h2, main h3')]
      .filter((heading) => heading.compareDocumentPosition(mark) & Node.DOCUMENT_POSITION_FOLLOWING);
    const rect = mark.getBoundingClientRect();
    return {
      heading: headingsBefore.at(-1)?.textContent?.trim() ?? null,
      onScreen: rect.top >= 0 && rect.bottom <= window.innerHeight,
    };
  });

  /** The accessible name of the focused element (aria-label, else its text). */
  const focusedElementName = () => page.evaluate(() => {
    const focused = document.activeElement;
    return focused?.getAttribute('aria-label') ?? focused?.textContent?.trim() ?? null;
  });

  const openMoreEditorActions = async () => {
    await page.locator('button[aria-label="More editor actions"]:visible').first().click();
    await settle(SETTLE_AFTER_MENU_MILLISECONDS);
  };

  /**
   * Runs an editor action that desktop shows as a header button and phones move into the More
   * menu (Previous, Next) or the action row (Details). Returns the clicked element's title.
   */
  const runEditorAction = async (namePattern) => {
    const visibleTextButton = page.locator('main button').filter({ hasText: namePattern, visible: true });
    const labelledButton = page.locator('main').getByRole('button', { name: namePattern }).filter({ visible: true });
    for (const candidate of [visibleTextButton, labelledButton]) {
      if (await candidate.count()) {
        const title = await candidate.first().getAttribute('title');
        await candidate.first().click();
        await settle(SETTLE_AFTER_MENU_MILLISECONDS);
        return title;
      }
    }
    await openMoreEditorActions();
    const menuItem = page.getByRole('menuitem', { name: namePattern }).first();
    const title = await menuItem.getAttribute('title');
    await menuItem.click();
    await settle(SETTLE_AFTER_MENU_MILLISECONDS);
    return title;
  };

  /** Read / Edit / Source: a tab on desktop, a "Note mode" menu on phones. */
  const switchNoteMode = async (modeLabel) => {
    const modeMenuTrigger = page.locator('button[aria-label^="Note mode:"]:visible');
    if (await modeMenuTrigger.count()) {
      await modeMenuTrigger.first().click();
      await page.getByRole('menuitemradio', { name: modeLabel }).first().click();
    } else {
      await page.getByRole('tab', { name: modeLabel }).first().click();
    }
    await settle();
  };

  /** Graph / Timeline: segmented buttons on desktop, a select on phones. */
  const selectGraphMode = async (modeId, modeLabel) => {
    const phoneSelect = page.locator('select.gv-mode-select:visible');
    if (await phoneSelect.count()) await phoneSelect.first().selectOption(modeId);
    else await page.locator('.gv-mode-segments button', { hasText: modeLabel }).first().click();
    await settle();
  };

  /** Phones show one Tasks board column at a time behind the header's tabs; desktop shows all. */
  const selectTaskBoardColumn = async (columnLabel) => {
    if (!isPhone) return;
    await page.locator('.task-board-tabs button:visible', { hasText: columnLabel }).first().click();
    await settle(SETTLE_AFTER_MENU_MILLISECONDS);
  };

  /** Tasks' view menu beside the title ("Board ▾"): picks Board or List. */
  const chooseTasksLayout = async (layoutLabel) => {
    await page.getByRole('button', { name: /^View as / }).first().click();
    await page.getByRole('menuitemradio', { name: layoutLabel, exact: true }).first().click();
    await settle();
  };

  /** The open note's property fields. Phones keep them in Details (header action row), which this
   * opens; desktop shows them under the title. */
  const noteProperties = async () => {
    const detailsToggle = page.locator('.editor-header-details-toggle:visible');
    if (await detailsToggle.count() && await detailsToggle.first().getAttribute('aria-expanded') !== 'true') {
      await detailsToggle.first().click();
      await settle(SETTLE_AFTER_MENU_MILLISECONDS);
    }
    return page.getByRole('group', { name: 'Note properties' }).filter({ visible: true }).first();
  };

  /** Picks an item from a table grid's "Table", "Row" or "Column" menu (the first grid shown). */
  const chooseFromTableMenu = async (menuName, itemName) => {
    await page.getByRole('group', { name: 'Table editing tools' }).first().getByRole('button', { name: menuName, exact: true }).click();
    await settle(SETTLE_AFTER_MENU_MILLISECONDS);
    await page.getByRole('menu', { name: `${menuName} actions` }).getByRole('menuitem', { name: itemName }).click();
    await settle(SETTLE_AFTER_MENU_MILLISECONDS);
  };

  /** The Tasks board column headed `columnLabel` (rendered on both layouts; hidden on phones
   * unless it is the selected one). */
  const taskBoardColumn = (columnLabel) => page.locator(`.task-board__column[aria-label="${columnLabel}"]`);

  /**
   * Presses Android system Back the way Tauri's AppPlugin does (scenarios with `androidWebView`).
   * Returns 'back dispatched' when the app had a back-button listener, else 'app exited'.
   */
  const triggerAndroidBack = async () => {
    const outcome = await page.evaluate(() => window.__E2E_MOCK_ANDROID.pressBack());
    await settle(SETTLE_AFTER_MENU_MILLISECONDS);
    return outcome;
  };

  /** Every Android outcome so far, oldest first ('back dispatched' / 'app exited'). */
  const androidEvents = () => page.evaluate(() => [...window.__E2E_MOCK_ANDROID.events]);

  const mockState = () => page.evaluate(() => {
    const state = window.__E2E_MOCK_STATE;
    return { saveCount: state.saveCount, trashedNoteIds: state.trashedNoteIds, createdNoteIds: state.createdNoteIds };
  });

  return {
    page, shot, profileName, colorScheme, isPhone, checkResults, settle, check, step, expectViewRendered, pageHeaderTitled,
    openDrawer, closeDrawer, navigate, openBookFromPicker, goBack, openListRow, searchInput, runSearch,
    searchPassageButton, editorFindCountText, activeFindMatchPlacement, focusedElementName,
    openMoreEditorActions, runEditorAction, switchNoteMode, selectGraphMode, selectTaskBoardColumn, chooseTasksLayout, noteProperties, chooseFromTableMenu, taskBoardColumn, mockState,
    triggerAndroidBack, androidEvents,
  };
}
