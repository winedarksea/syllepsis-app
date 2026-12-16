// Frontend review page 7: carry one of two identical open items and add one, with a partial save and
// a retry between; the task and its follow-up then say what was completed, carried, new and left
// behind, and link to each other. The checklist is ticked in place from List and Board, including
// right after typing in the editor and after a change made elsewhere.

import { FOLLOW_UP_FAULTS } from '../fixtures/followUpFaults.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const TASK_TITLE = 'Write up the elevation bias';
const FOLLOW_UP_TITLE = `Follow-up: ${TASK_TITLE}`;
const IDENTICAL_ITEM = 'Plot error by elevation';
const NEW_WORK = 'Verify the response arc height';
const TYPED_IN_EDITOR = '- [ ] Typed just before leaving';
const ORIGINAL_LINE = 'Done · 1 completed · 1 copied · 1 left behind · 1 new';
const FOLLOW_UP_LINE = 'Follow-up: 1 copied + 1 new';

const noteTitled = (page, title) => page.evaluate((noteTitle) => {
  const note = window.__E2E_MOCK_STATE.liveNotes().find((candidate) => candidate.title === noteTitle);
  return note ? { id: note.id, status: note.metadata.status ?? null, body: note.body } : null;
}, title);

const setBody = (page, title, body) => page.evaluate(({ noteTitle, nextBody }) => {
  const state = window.__E2E_MOCK_STATE;
  const note = state.liveNotes().find((candidate) => candidate.title === noteTitle);
  state.storeNote({ ...note, body: nextBody, baseline_body: nextBody });
}, { noteTitle: title, nextBody: body });

const noSidewaysScroll = (page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);

export default {
  name: 'task-handoff',
  description: 'Handoff counts and links on both tasks, ticking a checklist in List and Board, follow-ups for done tasks, Completion log',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    await setBody(page, TASK_TITLE, `- [x] Collect trial errors\n- [ ] ${IDENTICAL_ITEM}\n- [ ] ${IDENTICAL_ITEM}`);

    const checklistButton = (title) => page.getByRole('button', { name: new RegExp(`^Checklist of ${title}:`) }).filter({ visible: true }).first();
    const sheet = page.getByRole('dialog', { name: `Checklist: ${TASK_TITLE}` });
    const openChecklist = async () => {
      await checklistButton(TASK_TITLE).click();
      await sheet.getByRole('checkbox').first().waitFor({ state: 'visible' });
    };
    const closeChecklist = async () => {
      await sheet.getByRole('button', { name: 'Close' }).click();
      await sheet.waitFor({ state: 'hidden' });
      await settle();
    };

    await step('tick-right-after-typing', async () => {
      await context.navigate('Tasks');
      await context.expectViewRendered('Tasks', context.pageHeaderTitled('Tasks'));
      await context.chooseTasksLayout('List');
      await context.openListRow(TASK_TITLE);
      await context.switchNoteMode('Source');
      const source = page.locator('.editor-raw-textarea');
      await source.fill(`${await source.inputValue()}\n${TYPED_IN_EDITOR}`);
      // No wait: the editor's last save is still to come when the view changes. The phone editor
      // has Back in place of the navigation drawer.
      if (isPhone) await context.goBack();
      else await context.navigate('Tasks');
      await openChecklist();
      check('typed item is in the checklist', await sheet.getByRole('checkbox').count() === 4);
      await sheet.getByRole('checkbox').nth(3).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const { body } = await noteTitled(page, TASK_TITLE);
      check('typed text and tick both saved', body.includes('- [x] Typed just before leaving'), body);
      await shot('checklist-sheet');
      check('sheet: no sideways scroll', await noSidewaysScroll(page));
      await closeChecklist();
      await setBody(page, TASK_TITLE, `- [x] Collect trial errors\n- [ ] ${IDENTICAL_ITEM}\n- [ ] ${IDENTICAL_ITEM}`);
    });

    await step('quick-taps-on-identical-items', async () => {
      await context.chooseTasksLayout('Board');
      await context.selectTaskBoardColumn('To-Do');
      await openChecklist();
      await page.evaluate(() => {
        const boxes = document.querySelectorAll('.task-checklist-sheet input[type="checkbox"]');
        boxes[2].click();
        boxes[1].click();
        boxes[2].click();
      });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const { body, status } = await noteTitled(page, TASK_TITLE);
      check('quick taps: each hit its own item', body === `- [x] Collect trial errors\n- [x] ${IDENTICAL_ITEM}\n- [ ] ${IDENTICAL_ITEM}`, body);
      await sheet.getByRole('checkbox').nth(2).click();
      await sheet.getByRole('button', { name: 'Mark done' }).waitFor({ state: 'visible' });
      check('last tick: the task stays open', status !== 'done' && (await noteTitled(page, TASK_TITLE)).status !== 'done');
      await shot('checklist-all-checked');
    });

    await step('changed-elsewhere', async () => {
      const changedBody = `- [x] Collect trial errors\n- [ ] Added elsewhere\n- [ ] ${IDENTICAL_ITEM}\n- [ ] ${IDENTICAL_ITEM}`;
      await setBody(page, TASK_TITLE, changedBody);
      await sheet.getByRole('checkbox').nth(1).click();
      await sheet.getByRole('alert').filter({ hasText: 'changed elsewhere' }).waitFor({ state: 'visible' });
      check('changed elsewhere: nothing was ticked', (await noteTitled(page, TASK_TITLE)).body === changedBody);
      check('changed elsewhere: the current list is shown', await sheet.getByText('Added elsewhere').isVisible());
      await shot('checklist-changed-elsewhere');
      await closeChecklist();
      await setBody(page, TASK_TITLE, `- [x] Collect trial errors\n- [ ] ${IDENTICAL_ITEM}\n- [ ] ${IDENTICAL_ITEM}`);
    });

    const chooseStatusEntry = async (taskTitle, label) => {
      const moveButton = page.getByRole('button', { name: new RegExp(`^Move ${taskTitle},`) }).filter({ visible: true });
      const onPhoneBoard = isPhone && await moveButton.count() > 0;
      if (onPhoneBoard) await moveButton.first().click();
      else await page.getByRole('button', { name: new RegExp(`Change status of ${taskTitle}$`) }).first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot(`status-choices-${label.startsWith('Add') ? 'done' : 'open'}`);
      if (onPhoneBoard) await page.getByRole('dialog').getByRole('button', { name: label }).click();
      else await page.getByRole('menuitem', { name: label }).click();
    };

    await step('finish-with-follow-up', async () => {
      await chooseStatusEntry(TASK_TITLE, 'Finish with follow-up…');
      const dialog = page.getByRole('dialog', { name: `Finish “${TASK_TITLE}”?` });
      await dialog.waitFor({ state: 'visible' });
      await dialog.getByRole('checkbox').first().uncheck();
      await dialog.getByLabel('New work').fill(NEW_WORK);
      const outcome = await dialog.innerText();
      check('outcome: counts and what is left behind', outcome.includes('New task · 1 copied + 1 new · 1 left behind') && outcome.includes('Left behind:'), outcome);
      await dialog.getByRole('region', { name: 'What will change' }).scrollIntoViewIfNeeded();
      await shot('finish-preview');
      await page.evaluate((fault) => window.__E2E_MOCK_STATE.failNextWrite(fault), FOLLOW_UP_FAULTS.closeOriginal);
      await dialog.getByRole('button', { name: 'Finish and create follow-up' }).click();
      await dialog.getByRole('alert').waitFor({ state: 'visible' });
      await dialog.getByRole('button', { name: 'Finish with this follow-up' }).click();
      await dialog.waitFor({ state: 'hidden' });
      const { createdNoteIds } = await context.mockState();
      check('retry after a partial save: one follow-up', createdNoteIds.length === 1, createdNoteIds.join(', '));
      // On a 360px phone the toast would cover the rows the next steps press.
      await page.getByRole('button', { name: /^Dismiss/ }).first().click();
    });

    await step('handoff-lines', async () => {
      await context.selectTaskBoardColumn('Done');
      await page.getByText(ORIGINAL_LINE, { exact: true }).first().waitFor({ state: 'visible' });
      await shot('board-done');
      await context.selectTaskBoardColumn('To-Do');
      check('board: the follow-up says what it started with', await page.getByText(FOLLOW_UP_LINE, { exact: true }).first().isVisible());
      await shot('board-to-do');
      check('board: no sideways scroll', await noSidewaysScroll(page));
      await context.chooseTasksLayout('List');
      check('list: both lines shown', await page.getByText(ORIGINAL_LINE, { exact: true }).isVisible() && await page.getByText(FOLLOW_UP_LINE, { exact: true }).isVisible());
      await shot('list');
      check('list: no sideways scroll', await noSidewaysScroll(page));
    });

    await step('links-lead-both-ways', async () => {
      await page.getByRole('button', { name: `Open follow-up of ${TASK_TITLE}`, exact: true }).click();
      await settle();
      const properties = await context.noteProperties();
      check('editor: follow-up line in its properties', await properties.getByText(FOLLOW_UP_LINE, { exact: true }).isVisible());
      await shot('follow-up-in-editor');
      await properties.getByRole('button', { name: `Open original of ${FOLLOW_UP_TITLE}` }).click();
      await settle();
      const originalProperties = await context.noteProperties();
      check('editor: original line in its properties', await originalProperties.getByText(ORIGINAL_LINE, { exact: true }).isVisible());
      await shot('original-in-editor');
    });

    await step('trashed-follow-up', async () => {
      if (isPhone) {
        await context.goBack();
        await context.goBack();
      } else await context.navigate('Tasks');
      const followUp = await noteTitled(page, FOLLOW_UP_TITLE);
      await page.evaluate((id) => window.__TAURI_INTERNALS__.invoke('request_deletion', { id }), followUp.id);
      await page.getByRole('button', { name: `Open follow-up of ${TASK_TITLE}`, exact: true }).click();
      await page.getByText('The follow-up is in the Trash.').waitFor({ state: 'visible' });
      check('trashed follow-up: explained, not opened', await context.pageHeaderTitled('Tasks').first().isVisible());
      await shot('trashed-follow-up');
    });

    await step('follow-up-for-a-done-task', async () => {
      await chooseStatusEntry('Re-level the response arc', 'Add a follow-up…');
      const dialog = page.getByRole('dialog', { name: 'Add a follow-up to “Re-level the response arc”' });
      await dialog.getByLabel('New work').fill(NEW_WORK);
      await shot('add-follow-up');
      await dialog.getByRole('button', { name: 'Create follow-up' }).click();
      await dialog.waitFor({ state: 'hidden' });
      await page.getByText('Done · 1 new', { exact: true }).waitFor({ state: 'visible' });
    });

    await step('completion-log', async () => {
      await context.chooseTasksLayout('Completion log');
      await context.expectViewRendered('Completion log', page.getByText(/^Currently completed tasks/));
      check('log: the handoff is told there too', await page.getByText(ORIGINAL_LINE, { exact: true }).isVisible());
      await shot('completion-log');
      check('log: no sideways scroll', await noSidewaysScroll(page));
      await page.getByRole('button', { name: 'History', exact: true }).click();
      check('history: the finish and the handoff are told apart', await page.getByText('Done · Handed off', { exact: true }).first().isVisible());
      await shot('task-history');
      check('history: no sideways scroll', await noSidewaysScroll(page));
    });
  },
};
