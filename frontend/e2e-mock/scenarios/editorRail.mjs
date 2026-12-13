// The editor rail (work unit E2): at desktop width a note shows Outline, Related (with the reason),
// Links (linked from / links to) and Commentary beside it. Peeking a related note and opening it
// keeps the journal on the reading trail, so Back returns to it (plan scenario 2's peek part).
// Commentary docks in the rail; its empty state queues a fact-check. Phones keep today's layout:
// no rail.
import { JOURNAL_NOTE_TITLE } from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const LINKING_NOTE_TITLE = 'Response method';
const LINKED_TARGET_TITLE = 'Speaker arc geometry';
// Shares the journal's category, so the rail gives "Shares #journal" as its reason.
const RELATED_NOTE_TITLE = 'Pilot session notes';
const RELATED_REASON = 'Shares #journal';
const OUTLINE_HEADING = 'Trial 17';
const RAIL_SELECTOR = '.editor-rail';
const NOTE_TITLE_FIELD_NAME = 'Note title';
// The outline jump must leave its heading near the top of the note, not merely somewhere on screen.
const LANDED_HEADING_MAX_TOP_FRACTION_OF_VIEWPORT = 0.4;

function noteIdTitled(page, title) {
  return page.evaluate((wantedTitle) => window.__E2E_MOCK_STATE.liveNotes().find((note) => note.title === wantedTitle)?.id ?? null, title);
}

/** A link from another note to the journal ("Linked from") and one from the journal ("Links to"). */
async function addLinksAroundJournal(page) {
  const [journalId, linkingId, targetId] = await Promise.all(
    [JOURNAL_NOTE_TITLE, LINKING_NOTE_TITLE, LINKED_TARGET_TITLE].map((title) => noteIdTitled(page, title)),
  );
  await page.evaluate(([journal, linking, target, targetTitle]) => {
    const state = window.__E2E_MOCK_STATE;
    const linkingNote = state.noteById(linking);
    linkingNote.body = `${linkingNote.body}\n\nErrors per trial are in the [journal](syllepsis://note/${journal}).`;
    linkingNote.baseline_body = linkingNote.body;
    const journalNote = state.noteById(journal);
    journalNote.body = `${journalNote.body}\nSetup: [${targetTitle}](syllepsis://note/${target}).\n`;
    journalNote.baseline_body = journalNote.body;
  }, [journalId, linkingId, targetId, LINKED_TARGET_TITLE]);
}

const noteTitleValue = (page) => page.getByRole('textbox', { name: NOTE_TITLE_FIELD_NAME }).first().inputValue();

export default {
  name: 'editor-rail',
  description: 'Desktop rail with outline, related reasons, links and docked commentary; peek and Back; no rail on phones',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    await addLinksAroundJournal(page);
    const rail = () => page.locator(RAIL_SELECTOR);

    await step('open-journal', async () => {
      await context.runSearch(JOURNAL_NOTE_TITLE);
      await context.openListRow(JOURNAL_NOTE_TITLE);
      await context.switchNoteMode('Read');
      await context.expectViewRendered('Editor', page.locator('.editor-read-body'));
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPanelToggle);
    });

    if (isPhone) {
      await step('phone-keeps-overlay-layout', async () => {
        check('phone: no rail beside the note', await rail().count() === 0);
        await shot('phone-no-rail');
      });
      return;
    }

    await step('rail-sections', async () => {
      await rail().waitFor({ state: 'visible' });
      for (const section of ['Outline', 'Related', 'Links']) {
        check(`rail: ${section} section shown`, await rail().getByRole('region', { name: section }).count() === 1);
      }
      const relatedRow = rail().getByRole('button', { name: `Peek ${RELATED_NOTE_TITLE}: ${RELATED_REASON}` });
      await relatedRow.waitFor({ state: 'visible' });
      // Backlinks scan the book, so they load last in the editor's deferred queue.
      const linksSection = rail().getByRole('region', { name: 'Links' });
      const linkedFromRow = linksSection.getByRole('button', { name: `Peek ${LINKING_NOTE_TITLE}`, exact: true });
      await linkedFromRow.waitFor({ state: 'visible' });
      check('rail: linked from lists the linking note', await linkedFromRow.count() === 1);
      check('rail: links to lists the linked note', await linksSection.getByRole('button', { name: `Peek ${LINKED_TARGET_TITLE}`, exact: true }).count() === 1);
      check('rail: the related strip under the note gives way to the rail', await page.locator('.rc-root, .rc-state').count() === 0);
      await shot('rail');
      await linkedFromRow.scrollIntoViewIfNeeded();
      await shot('rail-links');
    });

    await step('outline-jump', async () => {
      await rail().getByRole('button', { name: OUTLINE_HEADING, exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const headingTop = await page.locator('.editor-read-body h2', { hasText: new RegExp(`^${OUTLINE_HEADING}$`) }).first()
        .evaluate((heading) => heading.getBoundingClientRect().top / window.innerHeight);
      check('outline: lands on its heading', headingTop >= 0 && headingTop < LANDED_HEADING_MAX_TOP_FRACTION_OF_VIEWPORT, headingTop);
      await shot('outline-jump');
    });

    await step('peek-related-and-back', async () => {
      await rail().getByRole('button', { name: `Peek ${RELATED_NOTE_TITLE}: ${RELATED_REASON}` }).click();
      const peek = page.getByRole('dialog', { name: RELATED_NOTE_TITLE });
      await peek.waitFor({ state: 'visible' });
      check('peek: the journal stays open beneath', await noteTitleValue(page) === JOURNAL_NOTE_TITLE);
      await shot('related-peek');
      await peek.getByRole('button', { name: 'Open', exact: true }).click();
      await settle();
      check('peek: Open shows the related note', await noteTitleValue(page) === RELATED_NOTE_TITLE, await noteTitleValue(page));
      await context.goBack();
      check('back: returns to the journal', await noteTitleValue(page) === JOURNAL_NOTE_TITLE, await noteTitleValue(page));
    });

    await step('docked-commentary-fact-check', async () => {
      await rail().getByRole('button', { name: 'Show commentary' }).click();
      const docked = rail().locator('.commentary-panel--docked');
      await docked.waitFor({ state: 'visible' });
      await docked.getByRole('button', { name: 'Run fact-check' }).click();
      await page.locator('.toast-message', { hasText: 'Fact-check queued' }).first().waitFor({ state: 'visible' });
      await shot('docked-commentary');
    });
  },
};
