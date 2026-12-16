// Plan scenario 4, second half: finishing a task that still has unchecked items. Plain Done on a
// task with nothing open stays one click. "Finish and create follow-up" with a failing create
// leaves the original open; a failure closing the original, Keep active and a later Done still
// end with exactly one follow-up (the same attempt is resumed), and the original done.

import { FOLLOW_UP_FAULTS } from '../fixtures/followUpFaults.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const TASK_WITH_OPEN_ITEMS = 'Write up the elevation bias';
const TASK_WITHOUT_CHECKLIST = 'Order replacement foam wedges';
const FOLLOW_UP_TITLE = `Follow-up: ${TASK_WITH_OPEN_ITEMS}`;
const TYPED_NEW_WORK = 'Ask Dana to review the figure';
const FINISH_BUTTON_NAME = 'Finish and create follow-up';
const RESUME_BUTTON_NAME = 'Finish with this follow-up';

/** The backend's view of a task and of the notes that link back to it. */
function taskRecord(page, title) {
  return page.evaluate((taskTitle) => {
    const state = window.__E2E_MOCK_STATE;
    const task = state.liveNotes().find((note) => note.title === taskTitle);
    const followUps = state.liveNotes().filter((note) => note.id !== task.id && note.body.includes(`syllepsis://note/${task.id}`));
    return {
      status: task.metadata.status ?? null,
      body: task.body,
      followUpIds: followUps.map((note) => note.id),
      followUpBodies: followUps.map((note) => note.body),
    };
  }, title);
}

const armFault = (page, faultName) => page.evaluate((name) => window.__E2E_MOCK_STATE.failNextWrite(name), faultName);

async function chooseTaskStatus(context, taskTitle, statusLabel) {
  const { page, settle } = context;
  await page.getByRole('button', { name: new RegExp(`Change status of ${taskTitle}$`) }).first().click();
  await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
  await page.getByRole('menuitemradio', { name: statusLabel, exact: true }).first().click();
  await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
}

export default {
  name: 'finish-with-follow-up',
  description: 'Done with unchecked items offers a follow-up; failures keep the task open; a retry creates one follow-up',
  async run(context) {
    const { page, shot, step, check, settle } = context;
    await context.openBookFromPicker('Sound localization');

    await step('tasks-list', async () => {
      await context.navigate('Tasks');
      await context.expectViewRendered('Tasks', context.pageHeaderTitled('Tasks'));
      await context.chooseTasksLayout('List');
    });

    await step('plain-done-is-one-click', async () => {
      await chooseTaskStatus(context, TASK_WITHOUT_CHECKLIST, 'Done');
      check('plain done: no finish dialog', await page.getByRole('dialog').count() === 0);
      check('plain done: saved', (await taskRecord(page, TASK_WITHOUT_CHECKLIST)).status === 'done');
    });

    const dialog = page.getByRole('dialog', { name: `Finish “${TASK_WITH_OPEN_ITEMS}”?` });
    const finishButton = dialog.getByRole('button', { name: FINISH_BUTTON_NAME });

    await step('done-offers-follow-up', async () => {
      await chooseTaskStatus(context, TASK_WITH_OPEN_ITEMS, 'Done');
      await dialog.waitFor({ state: 'visible' });
      const carried = await dialog.getByRole('checkbox').count();
      check('dialog: both unchecked items offered', carried === 2, `${carried} items`);
      await dialog.getByLabel('New work').fill(TYPED_NEW_WORK);
      const outcome = await dialog.innerText();
      check('dialog: says what the new task gets and that nothing is left behind', outcome.includes('New task · 2 copied + 1 new · 0 left behind'), outcome);
      check('dialog: each item is listed once', (await dialog.innerText()).split('Plot error by elevation').length === 2);
      await shot('finish-dialog');
      await dialog.getByRole('button', { name: 'Finish only…' }).click();
      const confirmation = page.getByRole('dialog', { name: `Finish “${TASK_WITH_OPEN_ITEMS}” only?` });
      check('finish only: names what stays unchecked', await confirmation.getByRole('listitem').count() === 2);
      await shot('finish-only');
      await confirmation.getByRole('button', { name: 'Back' }).click();
      check('finish only, back: typed work is still there', await dialog.getByLabel('New work').inputValue() === TYPED_NEW_WORK);
    });

    await step('failed-create-keeps-task-open', async () => {
      const bodyBefore = (await taskRecord(page, TASK_WITH_OPEN_ITEMS)).body;
      await armFault(page, FOLLOW_UP_FAULTS.createFollowUp);
      await finishButton.click();
      await dialog.getByRole('alert').waitFor({ state: 'visible' });
      const record = await taskRecord(page, TASK_WITH_OPEN_ITEMS);
      check('failed create: original still open', record.status !== 'done', String(record.status));
      check('failed create: original body untouched', record.body === bodyBefore);
      check('failed create: no follow-up', record.followUpIds.length === 0);
      check('failed create: dialog stays for a retry', await finishButton.isEnabled());
      check('failed create: choices still open, since nothing was saved', await dialog.getByLabel('New work').isEnabled());
      await shot('finish-failed-create');
    });

    await step('retry-creates-exactly-one-follow-up', async () => {
      await armFault(page, FOLLOW_UP_FAULTS.closeOriginal);
      await finishButton.click();
      await dialog.getByRole('alert').filter({ hasText: 'follow-up was saved' }).waitFor({ state: 'visible' });
      const afterPartialFailure = await taskRecord(page, TASK_WITH_OPEN_ITEMS);
      check('close failed: original still open', afterPartialFailure.status !== 'done');
      check('close failed: one follow-up saved', afterPartialFailure.followUpIds.length === 1);

      check('close failed: no plain Done that would orphan it', await dialog.getByRole('button', { name: 'Finish only…' }).count() === 0);
      check('close failed: says the follow-up is saved', await dialog.getByText('The follow-up is already saved').isVisible());
      await shot('follow-up-saved-task-open');

      await dialog.getByRole('button', { name: 'Keep active' }).click();
      await dialog.waitFor({ state: 'hidden' });
      await chooseTaskStatus(context, TASK_WITH_OPEN_ITEMS, 'Done');
      await dialog.waitFor({ state: 'visible' });
      await shot('follow-up-resumed');
      await dialog.getByRole('button', { name: RESUME_BUTTON_NAME }).click();
      await dialog.waitFor({ state: 'hidden' });
      await settle();
      const finished = await taskRecord(page, TASK_WITH_OPEN_ITEMS);
      check('retry: original done', finished.status === 'done', String(finished.status));
      check('retry: still exactly one follow-up', finished.followUpIds.length === 1, finished.followUpIds.join(', '));
      check('retry: follow-up holds the chosen and new items', /- \[ \] Plot error by elevation\n- \[ \] Draft paragraph for the report\n- \[ \] Ask Dana/.test(finished.followUpBodies[0] ?? ''));
      check('retry: original keeps its unchecked items', finished.body.includes('- [ ] Plot error by elevation'));
      const { createdNoteIds } = await context.mockState();
      check('retry: one note created in all', createdNoteIds.length === 1, createdNoteIds.join(', '));
      check('tasks list shows the follow-up', await page.locator('.list-row', { hasText: FOLLOW_UP_TITLE }).count() > 0);
      await shot('finished-with-follow-up');
    });
  },
};
