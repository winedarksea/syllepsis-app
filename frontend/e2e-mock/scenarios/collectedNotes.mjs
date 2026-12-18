// Collect for comparison (frontend review, page 9): a note from a Graph cluster, a passage from
// Search and a table from Related notes; back to the cluster with its selection intact; one draft
// that links all three, each link followed to its source; then one of them is PIN-locked and must
// be left out without being named.
import { JOURNAL_NOTE_TITLE, MOUNTING_ANGLE_PHRASE, TRIALS_MENTIONING_MOUNTING_ANGLE } from '../fixtures/books/soundLocalizationBook.js';
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const CLUSTER_LABEL = 'Methods';
const METHOD_TITLE = 'Response method';
const METHOD_OPENING_WORDS = 'Participants point a tracked wand';
const TABLE_TITLE = 'Speaker arc geometry';
const TABLE_ROWS = [['Speaker', 'Azimuth', 'Height', 'Aim', 'Cable'], ['S1', '-90°', 'ear', 'centre', 'red'], ['S7', '0°', 'ear', 'centre', 'blue']];
const PASSAGE_HEADING = `Trial ${TRIALS_MENTIONING_MOUNTING_ANGLE[1]}`;
const PASSAGE_SLUG = `trial-${TRIALS_MENTIONING_MOUNTING_ANGLE[1]}`;
const PASSAGE_TITLE = `${JOURNAL_NOTE_TITLE} › ${PASSAGE_HEADING}`;
const QUESTION = 'What explains the bias?';
const TYPED_ABOVE_LINKS = 'The arc, not the speakers.';
const LANDED_HEADING_MAX_TOP_FRACTION_OF_VIEWPORT = 0.4;

export default {
  name: 'collected-notes',
  description: 'Collect from Graph, Search and Related; compare; draft one linked note; a locked note is left out unnamed',
  async run(context) {
    const { page, shot, step, check, settle, navigate, isPhone } = context;
    await context.openBookFromPicker('Sound localization');
    const noteIdByTitle = await page.evaluate(() => Object.fromEntries(
      window.__E2E_MOCK_STATE.liveNotes().map((note) => [note.title, note.id]),
    ));
    await page.evaluate(async ([id, rows]) => {
      Object.assign(window.__E2E_MOCK_STATE.noteById(id), { type: 'table', body: '' });
      await window.__TAURI_INTERNALS__.invoke('save_table_data', { noteId: id, rows, expectedCsvRevision: 'absent' });
    }, [noteIdByTitle[TABLE_TITLE], TABLE_ROWS]);

    const graphPanel = page.getByRole('complementary', { name: 'Graph selection' });
    const selectedMember = graphPanel.getByRole('button', { name: new RegExp(`^${METHOD_TITLE}`), pressed: true });
    const collectToggle = (subject) => page.getByRole('button', { name: `Collect “${subject}”`, exact: true }).first();
    const collectedButton = (count) => page.getByRole('button', { name: `Collected this session · ${count}`, exact: true });
    const panel = page.getByRole('dialog', { name: 'Collected notes' });
    const openPanel = async (count) => {
      await collectedButton(count).click();
      await panel.getByRole('button', { name: /^Draft with/ }).waitFor({ state: 'visible' });
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    };
    const latestCreatedNote = () => page.evaluate(() => {
      const state = window.__E2E_MOCK_STATE;
      const { id, title, body, categories, sorted } = state.noteById(state.createdNoteIds.at(-1));
      return { id, title, body, categories, sorted, createdCount: state.createdNoteIds.length };
    });
    const pageScrollsSideways = () => page.evaluate(() => (
      document.documentElement.scrollWidth > document.documentElement.clientWidth
    ));
    const isCollected = async (subject) => await collectToggle(subject).getAttribute('aria-pressed') === 'true';

    await step('collect-from-graph', async () => {
      await navigate('Graph');
      await graphPanel.getByRole('list', { name: 'Clusters' }).getByRole('button', { name: new RegExp(`^${CLUSTER_LABEL}`) }).click();
      await settle();
      await shot('10-cluster-selected');
      await graphPanel.getByRole('button', { name: new RegExp(`^${METHOD_TITLE}`) }).click();
      await graphPanel.getByText(METHOD_OPENING_WORDS).waitFor({ state: 'visible' });
      check('graph: no Collected button while nothing is collected', await page.getByRole('button', { name: /^Collected this session/ }).count() === 0);
      await collectToggle(METHOD_TITLE).click();
      check('graph: the note shows as collected', await isCollected(METHOD_TITLE));
      // The similarity lines are on a canvas, which lists its drawn batches as "opacity:dash:count".
      const lineBatches = await page.locator('.gv-similarity-canvas').getAttribute('data-line-batches');
      const edgeOpacities = lineBatches.split(' ').filter(Boolean).map((batch) => Number(batch.split(':')[0]));
      check('graph: unrelated edges are dimmed', Math.min(...edgeOpacities) * 2 < Math.max(...edgeOpacities), lineBatches);
      await settle();
      check('graph: the Collected button stays in view', await collectedButton(1).evaluate((button) => {
        const rect = button.getBoundingClientRect();
        return button.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2));
      }));
      await shot('20-graph-collected');
    });

    await step('collect-passage-from-search', async () => {
      await context.runSearch(MOUNTING_ANGLE_PHRASE);
      await collectToggle(PASSAGE_HEADING).click();
      check('search: the passage shows as collected', await isCollected(PASSAGE_HEADING));
      const rowMenu = page.getByRole('button', { name: `Actions for ${JOURNAL_NOTE_TITLE}` });
      await rowMenu.click();
      await page.getByRole('menuitem', { name: 'Collect note' }).click();
      check('search: the whole note can be collected too', await page.locator('.sv-hit-collected').count() === 1 && await collectedButton(3).count() === 1);
      await rowMenu.click();
      await page.getByRole('menuitem', { name: 'Remove from collected' }).click();
      check('search: collecting is undone from the same menu', await page.locator('.sv-hit-collected').count() === 0 && await collectedButton(2).count() === 1);
      check('search: no sideways scroll', !(await pageScrollsSideways()));
      await shot('30-search-collected');
    });

    await step('collect-table-from-related', async () => {
      await context.runSearch(METHOD_TITLE);
      await page.getByRole('button', { name: METHOD_TITLE, exact: true }).first().click();
      await settle();
      if (isPhone) await page.getByRole('button', { name: /Related notes/ }).click();
      await collectToggle(TABLE_TITLE).click();
      check('related: the table shows as collected', await isCollected(TABLE_TITLE));
      await settle();
      await shot('40-related-collected');
    });

    await step('back-to-cluster-and-compare', async () => {
      await context.goBack();
      await navigate('Graph');
      await selectedMember.waitFor({ state: 'visible' });
      await openPanel(3);
      const titles = await panel.getByRole('heading', { level: 3 }).allInnerTexts();
      check('panel: lists the three in order', titles.join('|') === [METHOD_TITLE, PASSAGE_TITLE, TABLE_TITLE].join('|'), titles.join('|'));
      check('panel: shows the table’s headers', await panel.getByRole('columnheader', { name: 'Azimuth' }).count() === 1);
      check('panel: no sideways scroll', await panel.locator('.dialog-body').evaluate((body) => body.scrollWidth <= body.clientWidth));
      await shot('50-panel');
      await panel.getByRole('button', { name: `Peek at “${PASSAGE_TITLE}”` }).click();
      await page.locator('.note-peek .note-find-hit.active').waitFor({ state: 'visible' });
      await page.getByRole('dialog', { name: JOURNAL_NOTE_TITLE }).getByRole('button', { name: 'Close' }).click();
      await panel.getByRole('button', { name: 'Close', exact: true }).click();
      check('graph: closing the panel keeps the selection', await selectedMember.count() === 1);
      const focused = await context.focusedElementName();
      check('graph: focus returns to the Collected button', focused === 'Collected this session · 3', focused);
    });

    await step('draft', async () => {
      await openPanel(3);
      await panel.getByRole('textbox', { name: /^Question/ }).fill(QUESTION);
      await shot('60-panel-question');
      await panel.getByRole('button', { name: 'Draft with 3 links' }).click();
      await page.locator('[contenteditable="true"]').first().waitFor({ state: 'visible' });
      await settle();
      const draft = await latestCreatedNote();
      check('draft: one note, titled by the question', draft.createdCount === 1 && draft.title === QUESTION, JSON.stringify(draft));
      check('draft: no category and no place in the book', draft.categories.length === 0 && !draft.sorted);
      check('draft: links each source in order', draft.body.includes([
        `[${METHOD_TITLE}](syllepsis://note/${noteIdByTitle[METHOD_TITLE]})`,
        `[${PASSAGE_TITLE}](syllepsis://note/${noteIdByTitle[JOURNAL_NOTE_TITLE]}#${PASSAGE_SLUG})`,
        `[${TABLE_TITLE}](syllepsis://note/${noteIdByTitle[TABLE_TITLE]})`,
      ].join('\n\n')), draft.body);
      await shot('70-draft');
    });

    await step('follow-links-from-untouched-draft', async () => {
      await context.switchNoteMode('Read');
      const draftLink = (text) => page.locator('.editor-read-body a', { hasText: text }).first();
      await draftLink(PASSAGE_HEADING).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      const headingTop = await page.locator('main h2', { hasText: new RegExp(`^${PASSAGE_HEADING}$`) }).first()
        .evaluate((heading) => heading.getBoundingClientRect().top / window.innerHeight);
      check('links: the passage opens at its section', headingTop >= 0 && headingTop < LANDED_HEADING_MAX_TOP_FRACTION_OF_VIEWPORT, headingTop);
      await context.goBack();
      await draftLink(METHOD_TITLE).click();
      await page.locator('main').getByText(METHOD_OPENING_WORDS).first().waitFor({ state: 'visible' });
      await context.goBack();
      await draftLink(TABLE_TITLE).click();
      await page.locator('main').getByRole('group', { name: 'Table editing tools' }).first().waitFor({ state: 'visible' });
      await context.goBack();
      await context.goBack();
      await selectedMember.waitFor({ state: 'visible' });
      check('graph: Back from the draft keeps the selection', await selectedMember.count() === 1);
      const { trashedNoteIds } = await context.mockState();
      check('draft: kept although nothing was typed in it', trashedNoteIds.length === 0, trashedNoteIds.join());
      check('list: stays after drafting', await collectedButton(3).count() === 1);
    });

    await step('locked-note-is-left-out', async () => {
      await page.evaluate((id) => {
        Object.assign(window.__E2E_MOCK_STATE.noteById(id), { pin_locked: true, unlocked: false, body: '', summary: '' });
      }, noteIdByTitle[METHOD_TITLE]);
      await context.runSearch(MOUNTING_ANGLE_PHRASE);
      await openPanel(3);
      const panelText = await panel.innerText();
      check('locked: counted, not named', panelText.includes('1 collected note left out') && !panelText.includes(METHOD_TITLE), panelText);
      await shot('80-locked-left-out');
      await panel.getByRole('button', { name: 'Draft with 2 links' }).click();
      await page.locator('[contenteditable="true"]').first().waitFor({ state: 'visible' });
      await settle();
      check('locked: not in the new draft', !(await latestCreatedNote()).body.includes(METHOD_TITLE));
      await page.keyboard.type(TYPED_ABOVE_LINKS);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterAutosave);
      await context.goBack();
      const { body } = await latestCreatedNote();
      check('draft: typing starts above the links', body.startsWith(`${TYPED_ABOVE_LINKS}\n\n## Collected notes\n\n[`), body);
    });

    await step('clear-and-undo', async () => {
      await openPanel(3);
      await panel.getByRole('button', { name: 'Clear list' }).click();
      check('clear: the Collected button goes', await page.getByRole('button', { name: /^Collected this session/ }).count() === 0);
      await page.getByRole('button', { name: 'Undo: bring back the collected list' }).click();
      check('clear: Undo brings the list back', await collectedButton(3).count() === 1);
    });
  },
};
