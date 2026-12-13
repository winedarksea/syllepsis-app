// Plan E2E scenario 3, links while writing: from a draft, open the note lookup (⌘K on desktop,
// Insert ▸ Link to a note on phones), insert a link and keep typing at the same caret. The saved
// link then opens its note after the note is renamed, and after it is merged into another.
// Then heading links: Search copies a passage link, a `#heading` link lands on its section, and a
// link to a heading that is gone opens the note at the top and says so.
import { JOURNAL_NOTE_TITLE, MOUNTING_ANGLE_PHRASE } from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const DRAFT_NOTE_TITLE = 'Elevation bias hypothesis';
const LINKED_NOTE_TITLE = 'Response method';
const RENAMED_LINKED_NOTE_TITLE = 'Pointing method';
const MERGE_TARGET_TITLE = 'Speaker arc geometry';
const TEXT_BEFORE_LINK = ' See ';
const TEXT_AFTER_LINK = ' for details.';
const LINK_SHORTCUT = process.platform === 'darwin' ? 'Meta+k' : 'Control+k';
const INSERT_LINK_CHORD = process.platform === 'darwin' ? 'Meta+Enter' : 'Control+Enter';
const SAVE_SHORTCUT = process.platform === 'darwin' ? 'Meta+s' : 'Control+s';
const BODY_SELECTOR = '[contenteditable="true"]';
const DOCUMENT_END_KEY = process.platform === 'darwin' ? 'Meta+ArrowDown' : 'Control+End';
const LINKED_TRIAL_HEADING = 'Trial 17';
const LINKED_TRIAL_SLUG = 'trial-17';
const MISSING_HEADING_SLUG = 'trial-99';
// The linked heading must end up near the top of the scrolled body, not merely somewhere on screen.
const LANDED_HEADING_MAX_TOP_FRACTION_OF_VIEWPORT = 0.4;

function noteIdTitled(page, title) {
  return page.evaluate((wantedTitle) => window.__E2E_MOCK_STATE.liveNotes().find((note) => note.title === wantedTitle)?.id ?? null, title);
}

function storedBody(page, noteId) {
  return page.evaluate((id) => window.__E2E_MOCK_STATE.noteById(id).body, noteId);
}

export default {
  name: 'links-while-writing',
  description: 'Lookup from a draft inserts a link at the caret; the link survives a rename and a merge',
  async run(context) {
    const { page, shot, step, check, settle, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    const draftNoteId = await noteIdTitled(page, DRAFT_NOTE_TITLE);
    const linkedNoteId = await noteIdTitled(page, LINKED_NOTE_TITLE);
    const lookupDialog = () => page.getByRole('dialog', { name: 'Link to a note' });

    await step('open-draft', async () => {
      await context.runSearch(DRAFT_NOTE_TITLE);
      await context.openListRow(DRAFT_NOTE_TITLE);
      await context.switchNoteMode('Edit');
      await context.expectViewRendered('Editor', page.locator(BODY_SELECTOR));
      await page.locator(BODY_SELECTOR).first().click();
      await page.keyboard.press(DOCUMENT_END_KEY);
      await page.keyboard.type(TEXT_BEFORE_LINK);
    });

    await step('lookup', async () => {
      if (isPhone) {
        await page.getByRole('button', { name: 'Insert', exact: true }).filter({ visible: true }).first().click();
        await page.getByRole('button', { name: /^Link to a note/ }).filter({ visible: true }).first().click();
      } else {
        await page.keyboard.press(LINK_SHORTCUT);
      }
      await lookupDialog().waitFor({ state: 'visible' });
      check('lookup: opens over the draft (no Search view)', await page.locator('input.search-input').count() === 0);
      await page.keyboard.type(LINKED_NOTE_TITLE);
      await page.getByRole('option', { name: new RegExp(LINKED_NOTE_TITLE) }).first().waitFor({ state: 'visible' });
      await shot('lookup');
      check('lookup: the current note is not offered', await page.getByRole('option', { name: new RegExp(DRAFT_NOTE_TITLE) }).count() === 0);
    });

    await step('insert-and-keep-typing', async () => {
      await page.keyboard.press(INSERT_LINK_CHORD);
      await lookupDialog().waitFor({ state: 'detached' });
      await page.keyboard.type(TEXT_AFTER_LINK);
      const lastParagraphText = await page.locator(`${BODY_SELECTOR} p`).last().innerText();
      check('insert: typing resumes right after the link', lastParagraphText.endsWith(`See ${LINKED_NOTE_TITLE} for details.`), lastParagraphText);
      check('insert: the link is a link', await page.locator(`${BODY_SELECTOR} a`, { hasText: LINKED_NOTE_TITLE }).count() === 1);
      await shot('link-inserted');
      await page.keyboard.press(SAVE_SHORTCUT);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      const body = await storedBody(page, draftNoteId);
      check('save: stored as a titled note link', body.includes(`See [${LINKED_NOTE_TITLE}](syllepsis://note/${linkedNoteId}) for details.`), body.slice(-160));
    });

    await step('follow-after-rename', async () => {
      await page.evaluate(([id, title]) => window.__E2E_MOCK_STATE.renameNoteKeepingUlid(id, title), [linkedNoteId, RENAMED_LINKED_NOTE_TITLE]);
      await context.switchNoteMode('Read');
      await page.locator('.editor-read-body a', { hasText: LINKED_NOTE_TITLE }).first().click();
      await settle();
      const openedTitle = await page.getByRole('textbox', { name: 'Note title' }).first().inputValue();
      check('rename: the link opens the renamed note', openedTitle === RENAMED_LINKED_NOTE_TITLE, openedTitle);
      await shot('followed-after-rename');
      await context.goBack();
    });

    await step('follow-after-merge', async () => {
      const renamedId = await noteIdTitled(page, RENAMED_LINKED_NOTE_TITLE);
      const mergeTargetId = await noteIdTitled(page, MERGE_TARGET_TITLE);
      await page.evaluate(([sourceId, targetId]) => window.__E2E_MOCK_STATE.mergeNoteInto(sourceId, targetId), [renamedId, mergeTargetId]);
      await context.switchNoteMode('Read');
      await page.locator('.editor-read-body a', { hasText: LINKED_NOTE_TITLE }).first().click();
      await settle();
      const openedTitle = await page.getByRole('textbox', { name: 'Note title' }).first().inputValue();
      check('merge: the link opens the note it was merged into', openedTitle === MERGE_TARGET_TITLE, openedTitle);
    });

    await step('copy-passage-link', async () => {
      // Back past the draft to Search: phones reach the sidebar from list views only.
      await context.goBack();
      await context.goBack();
      await context.runSearch(MOUNTING_ANGLE_PHRASE);
      await page.getByRole('button', { name: `Link actions for ${JOURNAL_NOTE_TITLE}` }).first().click();
      const passageItem = page.getByRole('menuitem', { name: 'Copy passage link' });
      check('search: passage link names its section', (await passageItem.getAttribute('title'))?.includes('Trial'));
      await shot('row-link-menu');
      await passageItem.click();
      await page.locator('.toast-message', { hasText: /Copied a link to “Trial/ }).first().waitFor({ state: 'visible' });
    });

    await step('heading-links', async () => {
      const journalId = await noteIdTitled(page, JOURNAL_NOTE_TITLE);
      await page.evaluate(([id, journal, slug, missingSlug]) => {
        const note = window.__E2E_MOCK_STATE.noteById(id);
        note.body = `[Trial 17 notes](syllepsis://note/${journal}#${slug}) and [an old section](syllepsis://note/${journal}#${missingSlug})`;
        note.baseline_body = note.body;
      }, [draftNoteId, journalId, LINKED_TRIAL_SLUG, MISSING_HEADING_SLUG]);
      await context.runSearch(DRAFT_NOTE_TITLE);
      await context.openListRow(DRAFT_NOTE_TITLE);
      await context.switchNoteMode('Read');
      await page.locator('.editor-read-body a', { hasText: 'Trial 17 notes' }).first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPanelToggle);
      const headingTop = await page.locator('main h2', { hasText: new RegExp(`^${LINKED_TRIAL_HEADING}$`) }).first()
        .evaluate((heading) => heading.getBoundingClientRect().top / window.innerHeight);
      check('heading link: lands on its section', headingTop >= 0 && headingTop < LANDED_HEADING_MAX_TOP_FRACTION_OF_VIEWPORT, headingTop);
      await shot('heading-link-landed');
      await context.goBack();
      await page.locator('.editor-read-body a', { hasText: 'an old section' }).first().click();
      await page.locator('.toast-message', { hasText: `#${MISSING_HEADING_SLUG}` }).first().waitFor({ state: 'visible' });
      check('missing heading: opens the note', await page.getByRole('textbox', { name: 'Note title' }).first().inputValue() === JOURNAL_NOTE_TITLE);
      await shot('missing-heading-notice');
    });
  },
};
