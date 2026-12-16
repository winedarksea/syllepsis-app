// Notebox rows answer one question per view (review page 4): the whole due date is readable on a
// phone with enlarged text, a checklist names its next item and counted progress, a locked one
// reveals nothing, placement suggestions stay in To place, and the sidebar count says what it is.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const CHECKLIST_TASK_TITLE = 'Write up the elevation bias';
const DUE_TASK_TITLE = 'Order replacement foam wedges';
const FINISHED_TASK_TITLE = 'Re-level the response arc';
const LOCKED_NOTE_TITLE = 'Calibration passphrases';
const LONG_DUE_TITLE = 'Order replacement foam wedges for the speaker arc before the second pilot block starts';
const ENLARGED_TEXT_SCALE = 1.3;
const MIN_TOUCH_TARGET_PX = 40;
/** Longer than ROW_SHIFT_CLICK_GUARD_MS: clicks in the list are dropped just after a row leaves. */
const DOUBLE_CLICK_GUARD_MILLISECONDS = 600;

export default {
  name: 'notebox-rows',
  description: 'Notebox rows: whole due dates, next item and progress, locked notes, To place actions, sidebar count',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    const rowTitled = (title) => page.locator('.notebox-row').filter({ has: page.locator('.list-row__title', { hasText: title }) }).first();
    const chooseScope = async (label) => {
      await page.getByRole('button', { name: /^Showing:/ }).first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await page.getByRole('menuitemradio', { name: label }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
    };
    const noSidewaysScroll = () => page.evaluate(() => (
      document.documentElement.scrollWidth <= window.innerWidth
      && [...document.querySelectorAll('.uq-list')].every((list) => list.scrollWidth <= list.clientWidth)
    ));
    /** Every fact is whole: not ellipsized, and inside its row. */
    const cutFacts = () => page.evaluate(() => [...document.querySelectorAll('.list-row__facts > :not(.list-row__fact--shortens)')]
      .filter((fact) => {
        const line = fact.closest('.list-row__meta-line').getBoundingClientRect();
        const box = fact.getBoundingClientRect();
        return fact.scrollWidth > fact.clientWidth + 1 || box.right > line.right + 1 || box.bottom > line.bottom + 1;
      }).map((fact) => fact.textContent));
    /** Dates that left the end of the title line: wrapped below it, or past the row's edge. */
    const misplacedDates = () => page.evaluate(() => [...document.querySelectorAll('.list-row__heading-date')].filter((date) => {
      const heading = date.closest('.list-row__heading').getBoundingClientRect();
      const title = date.closest('.list-row__heading').querySelector('.list-row__title').getBoundingClientRect();
      const box = date.getBoundingClientRect();
      return Math.abs(box.right - heading.right) > 1 || box.top >= title.bottom || box.left < title.right - 1;
    }).map((date) => date.textContent));
    const checkLayout = async (label) => {
      check(`${label}: no sideways scroll`, await noSidewaysScroll());
      const cut = await cutFacts();
      check(`${label}: no fact is cut`, cut.length === 0, cut.join(' | '));
      const misplaced = await misplacedDates();
      check(`${label}: dates end the title line`, misplaced.length === 0, misplaced.join(' | '));
    };

    await step('prepare-notes', async () => {
      await page.evaluate(([dueTitle, longTitle, checklistTitle, lockedTitle]) => {
        const notes = window.__E2E_MOCK_STATE.liveNotes();
        const titled = (title) => notes.find((note) => note.title === title);
        const due = titled(dueTitle);
        due.title = longTitle;
        due.metadata.lifecycle = { ...due.metadata.lifecycle, hidden: true };
        const locked = titled('Pilot session notes');
        locked.title = lockedTitle;
        locked.pin_locked = true;
        // Only a broken backend would send these for a locked note; the row must not trust it.
        locked.summary = 'SECRET summary';
        locked.body = '- [ ] SECRET item\n- [x] SECRET done';
        titled('Check speaker bracket torque').metadata.lifecycle = { reference_only: true };
        titled(checklistTitle).categories = ['analysis', 'equipment', 'methods', 'journal'];
      }, [DUE_TASK_TITLE, LONG_DUE_TITLE, CHECKLIST_TASK_TITLE, LOCKED_NOTE_TITLE]);
      await context.navigate('Search');
      await context.navigate('Notebox');
    });

    await step('recent', async () => {
      const checklistText = await rowTitled(CHECKLIST_TASK_TITLE).innerText();
      check('recent: the checklist names its next item', checklistText.includes('Next · Plot error by elevation'), checklistText);
      check('recent: counted progress', checklistText.includes('1 of 3 done'), checklistText);
      check('recent: no run-on checklist preview', !/Collect trial errors|Draft paragraph/.test(checklistText), checklistText);
      check('recent: the whole due date', (await rowTitled(LONG_DUE_TITLE).innerText()).includes('Due Dec 16'));
      const finishedText = await rowTitled(FINISHED_TASK_TITLE).innerText();
      check('recent: finished work reads Done without a due date', finishedText.includes('Done') && !finishedText.includes('Due'), finishedText);
      const lockedText = await rowTitled(LOCKED_NOTE_TITLE).innerText();
      check('recent: a locked checklist reveals nothing', !/SECRET|Next|of 2/.test(lockedText), lockedText);
      check('recent: reference-only reads Outside manuscript', (await rowTitled('Check speaker bracket torque').innerText()).includes('Outside manuscript'));
      check('recent: the default standing goes unsaid', !(await page.locator('.uq-list').innerText()).includes('Not in book'));
      check('recent: no placement suggestion or action', await page.locator('.notebox-row__suggestion, .notebox-row__actions').count() === 0);
      await checkLayout('recent');
      await shot('recent');
      await page.locator('.uq-list').evaluate((list) => { list.scrollTop = list.clientHeight / 2; });
      await shot('recent-scrolled');
    });

    await step('row-tint', async () => {
      if (isPhone) return;
      const row = rowTitled(LONG_DUE_TITLE);
      await row.locator('.list-row__body').hover();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const tint = () => row.evaluate((element) => getComputedStyle(element).backgroundColor);
      const fromBody = await tint();
      await row.locator('.notebox-row__status-trigger').hover();
      check('tint: the whole row, also from its footer', fromBody !== 'rgba(0, 0, 0, 0)' && await tint() === fromBody, fromBody);
      await shot('row-hover');
    });

    await step('to-place', async () => {
      await chooseScope('To place');
      const row = rowTitled(CHECKLIST_TASK_TITLE);
      check('to place: a suggested destination', (await row.innerText()).includes('Suggested:'));
      const buttons = [
        row.getByRole('button', { name: `Keep as reference: ${CHECKLIST_TASK_TITLE}` }),
        row.getByRole('button', { name: `Place ${CHECKLIST_TASK_TITLE} in book…` }),
      ];
      const [keepBox, placeBox] = await Promise.all(buttons.map((button) => button.boundingBox()));
      check('to place: both choices on one line', Math.abs(keepBox.y - placeBox.y) < 1, JSON.stringify([keepBox, placeBox]));
      if (isPhone) check('to place: touch targets hold', Math.min(keepBox.height, placeBox.height) >= MIN_TOUCH_TARGET_PX, `${keepBox.height}`);
      await checkLayout('to place');
      await shot('to-place');

      await buttons[0].focus();
      await page.keyboard.press('Tab');
      check('to place: Tab goes from Keep to Place', await context.focusedElementName() === `Place ${CHECKLIST_TASK_TITLE} in book…`);

      await buttons[0].click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('to place: the kept note leaves the list', await rowTitled(CHECKLIST_TASK_TITLE).count() === 0);
      await page.getByRole('button', { name: /^Undo: Kept/ }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('to place: Undo brings it back', await rowTitled(CHECKLIST_TASK_TITLE).count() === 1);
      const rowText = await rowTitled(CHECKLIST_TASK_TITLE).innerText();
      check('to place: the row still counts its checklist after a write', rowText.includes('1 of 3 done'), rowText);
    });

    await step('row-leaves', async () => {
      const titles = () => page.locator('.notebox-row .list-row__title').allInnerTexts();
      const before = await titles();
      const keepName = (title) => `Keep as reference: ${title}`;
      await page.getByRole('button', { name: keepName(before[0]), exact: true }).dblclick();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('row leaves: a double click keeps one note', (await titles()).join('|') === before.slice(1).join('|'), (await titles()).join(' | '));
      await page.getByRole('button', { name: /^Undo: Kept/ }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await page.waitForTimeout(DOUBLE_CLICK_GUARD_MILLISECONDS);

      await page.getByRole('button', { name: keepName(before[0]), exact: true }).focus();
      await page.keyboard.press('Enter');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('row leaves: focus goes to the next row\'s Keep as reference', await context.focusedElementName() === keepName(before[1]), await context.focusedElementName());
      await shot('row-leaves-focus');
      await page.getByRole('button', { name: /^Undo: Kept/ }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await page.waitForTimeout(DOUBLE_CLICK_GUARD_MILLISECONDS);

      // Through the real dialog, which first hands focus back to the button that opened it.
      const suggested = page.locator('.notebox-row').filter({ has: page.locator('.notebox-row__suggestion') }).first();
      const placedTitle = await suggested.locator('.list-row__title').innerText();
      const nextTitle = before[before.indexOf(placedTitle) + 1];
      await page.getByRole('button', { name: `Place ${placedTitle} in book…`, exact: true }).focus();
      await page.keyboard.press('Enter');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPreviewRefresh);
      const placeInBook = page.getByRole('dialog').getByRole('button', { name: /^Place in book$/ });
      await placeInBook.focus();
      await page.keyboard.press('Enter');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('row leaves: the placed note is gone', !(await titles()).includes(placedTitle));
      // The next row is the locked note, which cannot be placed: its open button stands in.
      const focusedRowTitle = await page.evaluate(() => (
        document.activeElement.matches('.list-row__body') && document.activeElement.querySelector('.list-row__title').textContent));
      check('row leaves: focus goes to the locked next row', nextTitle === LOCKED_NOTE_TITLE && focusedRowTitle === nextTitle, `${nextTitle} / ${focusedRowTitle}`);
    });

    await step('place-and-next-then-cancel', async () => {
      await page.waitForTimeout(DOUBLE_CLICK_GUARD_MILLISECONDS);
      const placeButtons = page.locator('.notebox-row').filter({ has: page.locator('.notebox-row__suggestion') }).locator('.notebox-row__place');
      await placeButtons.first().focus();
      const firstName = await context.focusedElementName();
      await page.keyboard.press('Enter');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPreviewRefresh);
      await page.getByRole('dialog').getByRole('button', { name: 'Place and next' }).focus();
      await page.keyboard.press('Enter');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      check('place and next: the next dialog is open', await page.getByRole('dialog').count() === 1);
      await page.keyboard.press('Escape');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterDialogLoad);
      const focusedName = await context.focusedElementName();
      check('place and next: Cancel returns to a row in the list',
        focusedName !== firstName && await page.evaluate(() => Boolean(document.activeElement.closest('.notebox-row'))), focusedName);
    });

    await step('finish-with-follow-up', async () => {
      await chooseScope('Recent');
      const openStatusMenuOf = async (title) => {
        await rowTitled(title).locator('.notebox-row__status-trigger').click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      };
      await openStatusMenuOf(CHECKLIST_TASK_TITLE);
      await shot('status-menu');
      await page.getByRole('menuitem', { name: 'Finish with follow-up…' }).click();
      const dialog = page.getByRole('dialog', { name: `Finish “${CHECKLIST_TASK_TITLE}”?` });
      await dialog.waitFor({ state: 'visible' });
      check('follow-up: both open items offered', await dialog.getByRole('checkbox').count() === 2);
      await dialog.getByRole('button', { name: 'Finish and create follow-up' }).click();
      await dialog.waitFor({ state: 'detached' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('follow-up: the new task is listed', await rowTitled(`Follow-up: ${CHECKLIST_TASK_TITLE}`).count() === 1);
      const original = page.getByRole('button', { name: `Status of ${CHECKLIST_TASK_TITLE}: Done`, exact: true });
      check('follow-up: the original is done', await original.count() === 1);
      await original.click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      check('follow-up: not offered twice', await page.getByRole('menuitemradio').count() > 0
        && await page.getByRole('menuitem', { name: /follow-up…$/ }).count() === 0);
      await page.keyboard.press('Escape');
      await chooseScope('To place');
    });

    await step('sidebar-count', async () => {
      const listed = await page.locator('.notebox-row').count();
      await context.openDrawer();
      const entry = page.locator('.sidebar').getByRole('button', { name: /^Notebox, / });
      check('sidebar: the count is what To place lists', await entry.getAttribute('aria-label') === `Notebox, ${listed} to place`, await entry.getAttribute('aria-label'));
      check('sidebar: the count explains itself visibly', (await entry.innerText()).includes(`${listed} to place`));
      await shot('sidebar');
      await context.closeDrawer();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    });

    await step('enlarged-text', async () => {
      // Scales the type tokens, as Android's font size setting scales every text.
      await page.evaluate((scale) => {
        const root = document.documentElement;
        const style = getComputedStyle(root);
        const tokens = ['--font-size-xs', '--font-size-meta', '--font-size-sm', '--font-size-base', '--font-size-lg', '--font-size-xl', '--list-row-title-size', '--list-row-preview-size', '--list-row-facts-size'];
        // Read all first: one token may refer to another that is already scaled.
        const sizes = tokens.map((token) => parseFloat(style.getPropertyValue(token)));
        tokens.forEach((token, index) => root.style.setProperty(token, `${sizes[index] * scale}px`));
      }, ENLARGED_TEXT_SCALE);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await checkLayout('enlarged to place');
      await shot('enlarged-to-place');
      await chooseScope('Recent');
      await rowTitled(LONG_DUE_TITLE).scrollIntoViewIfNeeded();
      check('enlarged: the whole due date', (await rowTitled(LONG_DUE_TITLE).innerText()).includes('Due Dec 16'));
      await checkLayout('enlarged recent');
      await shot('enlarged-recent');
      await rowTitled(FINISHED_TASK_TITLE).scrollIntoViewIfNeeded();
      await shot('enlarged-recent-top');
    });

    await step('category-page', async () => {
      await context.navigate('Equipment');
      await checkLayout('category');
      await shot('category');
    });
  },
};
