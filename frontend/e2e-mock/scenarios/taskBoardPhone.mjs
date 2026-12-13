// Plan E2E scenario 5 (board on phone): with 14 cards in To-Do, the bottom card's status control
// (Move sheet on phones, the status menu on desktop) stays inside the viewport, and Done on a
// task with unchecked items opens Finish rather than writing. The importance filter (a sheet on
// phones) stays inside the viewport. Phones show no drag handle and no repeated column heading.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const TO_DO_COLUMN_CARD_COUNT = 14;
const SEEDED_TASK_TITLE_PREFIX = 'Check mic stand';
// Older than every fixture note, so the seeded tasks sort to the bottom of To-Do (undated tasks
// sort by most recently updated first).
const SEEDED_TASK_UPDATED_YEAR = 2020;
// Sub-pixel rounding between bounding boxes and the viewport size.
const LAYOUT_TOLERANCE_PIXELS = 1;

function insideViewport(box, viewport) {
  return !!box && box.y >= -LAYOUT_TOLERANCE_PIXELS && box.x >= -LAYOUT_TOLERANCE_PIXELS
    && box.y + box.height <= viewport.height + LAYOUT_TOLERANCE_PIXELS
    && box.x + box.width <= viewport.width + LAYOUT_TOLERANCE_PIXELS;
}

/** Adds open to-dos, each with an unchecked item, until To-Do holds `targetCount` tasks. */
function seedToDoColumn(page, targetCount) {
  return page.evaluate(({ count, titlePrefix, updatedYear }) => {
    const state = window.__E2E_MOCK_STATE;
    const inToDoColumn = (note) => (note.metadata.classification.kind === 'todo' || !!note.metadata.status)
      && !['active', 'done', 'cancelled'].includes(note.metadata.status);
    const template = state.liveNotes().find((note) => note.metadata.classification.kind === 'todo');
    const seededTitles = [];
    for (let index = state.liveNotes().filter(inToDoColumn).length; index < count; index += 1) {
      const note = JSON.parse(JSON.stringify(template));
      const title = `${titlePrefix} ${index + 1}`;
      Object.assign(note, {
        id: `seeded-board-task-${index}`, title, categories: ['equipment'],
        body: `- [x] Find the stand\n- [ ] Tighten the clamp on stand ${index + 1}`,
      });
      note.baseline_body = note.body;
      note.metadata.status = 'open';
      note.metadata.dates = {
        created: `${updatedYear}-01-01T09:00:00Z`,
        updated: new Date(Date.UTC(updatedYear, 0, 1 + index)).toISOString(),
      };
      state.storeNote(note);
      seededTitles.push(title);
    }
    return seededTitles;
  }, { count: targetCount, titlePrefix: SEEDED_TASK_TITLE_PREFIX, updatedYear: SEEDED_TASK_UPDATED_YEAR });
}

const noteStatus = (page, title) => page.evaluate(
  (noteTitle) => window.__E2E_MOCK_STATE.liveNotes().find((note) => note.title === noteTitle)?.metadata.status ?? null,
  title,
);

export default {
  name: 'task-board-phone',
  description: 'Move on the bottom card of a 14-card column, filter sheet in the viewport, Done with unchecked items opens Finish',
  async run(context) {
    const { page, shot, step, check, settle, isPhone, expectViewRendered, pageHeaderTitled } = context;
    await context.openBookFromPicker('Sound localization');
    const viewport = page.viewportSize();
    await seedToDoColumn(page, TO_DO_COLUMN_CARD_COUNT);

    const toDo = context.taskBoardColumn('To-Do');
    const bottomCard = toDo.locator('.task-card').last();

    await step('board-14-cards', async () => {
      await context.navigate('Tasks');
      await expectViewRendered('Tasks', pageHeaderTitled('Tasks'));
      await page.getByRole('button', { name: 'Board', exact: true }).first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await context.selectTaskBoardColumn('To-Do');
      const cardCount = await toDo.locator('.task-card').count();
      check('board: To-Do holds 14 cards', cardCount === TO_DO_COLUMN_CARD_COUNT, String(cardCount));
      if (isPhone) {
        check('phone: no drag handles', await page.locator('.task-card__drag-handle').count() === 0);
        check('phone: column heading not repeated under the tabs', !(await toDo.locator('.task-board__column-head').isVisible()));
      } else {
        check('desktop: drag handles kept', await toDo.locator('.task-card__drag-handle').count() === cardCount);
      }
      await shot('board-to-do');
    });

    const bottomTitle = (await bottomCard.locator('.task-card__title').innerText()).trim();
    const finishDialog = page.getByRole('dialog', { name: `Finish “${bottomTitle}”?` });

    await step('move-bottom-card-to-done', async () => {
      await bottomCard.evaluate((card) => card.scrollIntoView({ block: 'end' }));
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('bottom card is a seeded task with an unchecked item', bottomTitle.startsWith(SEEDED_TASK_TITLE_PREFIX), bottomTitle);
      if (isPhone) {
        await bottomCard.getByRole('button', { name: new RegExp(`^Move ${bottomTitle}`) }).click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        const sheet = page.getByRole('dialog', { name: `Move “${bottomTitle}”` });
        check('move sheet: inside the viewport', insideViewport(await sheet.boundingBox(), viewport));
        check('move sheet: current status marked', (await sheet.locator('[aria-current="true"]').innerText()).includes('Open'));
        await shot('move-sheet');
        await sheet.getByRole('button', { name: /^Done/ }).click();
      } else {
        await bottomCard.getByRole('button', { name: new RegExp(`Change status of ${bottomTitle}$`) }).click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        check('status menu: inside the viewport', insideViewport(await page.getByRole('menu').boundingBox(), viewport));
        await shot('status-menu');
        await page.getByRole('menuitemradio', { name: 'Done', exact: true }).click();
      }
      await finishDialog.waitFor({ state: 'visible' });
      check('done with unchecked items opens Finish', await finishDialog.isVisible());
      check('finish: the task is not written yet', await noteStatus(page, bottomTitle) === 'open');
      await shot('finish-from-bottom-card');
      await finishDialog.getByRole('button', { name: 'Keep active' }).click();
      await finishDialog.waitFor({ state: 'hidden' });
      check('keep active: still open', await noteStatus(page, bottomTitle) === 'open');
    });

    if (isPhone) {
      await step('move-bottom-card-to-in-progress', async () => {
        await bottomCard.getByRole('button', { name: new RegExp(`^Move ${bottomTitle}`) }).click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        await page.getByRole('dialog', { name: `Move “${bottomTitle}”` }).getByRole('button', { name: /^In progress/ }).click();
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
        check('move: saved as In progress', await noteStatus(page, bottomTitle) === 'active');
        check('move: card left To-Do', await toDo.locator('.task-card', { hasText: bottomTitle }).count() === 0);
        await context.selectTaskBoardColumn('In progress');
        const inProgress = context.taskBoardColumn('In progress');
        check('move: card now in In progress', await inProgress.locator('.task-card', { hasText: bottomTitle }).count() === 1);
      });
    }

    await step('importance-filter-in-viewport', async () => {
      // Desktop keeps the <details> dropdown, whose <summary> has no button role.
      const filterTrigger = isPhone
        ? page.getByRole('button', { name: /All importance/ }).first()
        : page.locator('.task-filter-menu summary', { hasText: 'All importance' }).first();
      await filterTrigger.click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const filterSurface = isPhone
        ? page.getByRole('dialog', { name: 'Importance' })
        : page.locator('.task-filter-menu__panel:visible');
      const filterBox = await filterSurface.boundingBox();
      check('filter: inside the viewport', insideViewport(filterBox, viewport), JSON.stringify({ filterBox, viewport }));
      check('filter: offers every importance', await filterSurface.getByRole('checkbox').count() === 3);
      await shot('importance-filter');
      if (isPhone) await filterSurface.getByRole('button', { name: 'Done' }).click();
      else await filterTrigger.click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    });
  },
};
