// Import a PDF as a source (the mocked plugin's preview carries page ranges), then see the source in
// the Notebox (row badges with pages, the "Sources / My notes" filter, the badge listing one source),
// in the editor and on Search rows. An excerpt opens in Read with its source on show; "Add my note"
// writes a separate note that is the writer's own and whose citation leads back. Last, a second
// import is kept outside the manuscript.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const SOURCE_TITLE = 'Chen et al.';
/** The mocked PDF yields four sections; the second sits on page 12, the third on pages 12–13. */
const IMPORTED_SECTION_COUNT = 4;
const SINGLE_PAGE_ROW_TITLE = 'Mounting angle and elevation cues';
const PAGE_RANGE_ROW_TITLE = 'Head shadow at high frequencies';
const OWN_NOTE_TITLE = 'Blauert — Spatial Hearing';
const LONG_SOURCE_TITLE = 'Spectral and interaural cues in the vertical localization of broadband sound by human listeners';
const SINGLE_PAGE_CITATION = `${SOURCE_TITLE}, p. 12`;
const ANNOTATION_TEXT = 'check whether the response arc was below eye level.';

export default {
  name: 'source-import',
  description: 'Import a PDF as a source: badges, filters, excerpt in Read, my note on it, keep as reference',
  async run(context) {
    const { page, shot, step, check, navigate, settle, expectViewRendered, pageHeaderTitled } = context;
    await context.openBookFromPicker('Sound localization');
    const rowTitled = (title) => page.locator('.list-row').filter({ has: page.locator('.list-row__title', { hasText: title }) }).first();
    const sourceLabel = () => page.locator('.editor-source-line .source-badge__label').filter({ visible: true }).first();
    const shownSourceLabel = async () => (await sourceLabel().textContent()).trim();
    const myNotesSection = () => page.getByRole('region', { name: 'My notes on this excerpt' });
    const myNotesHeading = () => myNotesSection().getByRole('heading', { name: /^My notes/ });
    const addMyNoteButton = () => myNotesSection().getByRole('button', { name: 'Add my note' });
    const newNoteBody = () => page.locator('.lexical-content-editable').first();
    const detailsAreOpen = () => page.getByRole('button', { name: /^Details/ }).filter({ visible: true }).first().getAttribute('aria-expanded');
    const openRow = async (title) => {
      await rowTitled(title).locator('.list-row__body').click();
      await sourceLabel().waitFor({ state: 'visible' });
      await settle();
    };
    const sourceFilterChip = () => page.getByRole('button', { name: `Remove filter: notes from ${SOURCE_TITLE}` });
    const shownRowTitles = () => page.locator('.list-row__title').allInnerTexts();

    await step('import-as-source', async () => {
      await navigate('Note Import');
      await expectViewRendered('Note Import', pageHeaderTitled('Note Import'));
      await page.getByRole('combobox', { name: 'Import from' }).selectOption('pdf-import');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await page.getByRole('button', { name: 'Choose PDF import' }).click();
      await page.locator('.ti-preview-item').first().waitFor({ state: 'visible' });
      const pageLabels = await page.locator('.ti-item-pages').allInnerTexts();
      check('preview: items show their pages', pageLabels.includes('p. 12') && pageLabels.includes('pp. 12–13'), pageLabels.join(', '));

      await page.getByRole('button', { name: 'External source' }).click();
      const titleField = page.getByLabel('Source title');
      check('import: title prefilled from the file', (await titleField.inputValue()) === 'chen-2024-localization', await titleField.inputValue());
      check('import: kind prefilled as PDF', (await page.getByLabel('Kind').inputValue()) === 'pdf');
      await titleField.fill('');
      check('import: blocked without a source title', await page.getByRole('button', { name: /^Import \d+ notes?$/ }).isDisabled());
      await titleField.fill(SOURCE_TITLE);
      await shot('import-as-source');

      await page.getByRole('button', { name: `Import ${IMPORTED_SECTION_COUNT} notes` }).click();
      await page.getByText(/Imported 4 notes|4 notes imported/).first().waitFor({ state: 'visible' }).catch(() => {});
      await settle();
      const created = (await context.mockState()).createdNoteIds.length;
      check('import: every section saved', created === IMPORTED_SECTION_COUNT, String(created));
      await shot('import-done');
    });

    await step('notebox-source-rows', async () => {
      await navigate('Notebox');
      await expectViewRendered('Notebox', pageHeaderTitled('Notebox'));
      const singlePageBadge = rowTitled(SINGLE_PAGE_ROW_TITLE).locator('.source-badge');
      const singlePageBadgeLabel = singlePageBadge.locator('.source-badge__label');
      check('rows: badge shows title, kind and page', (await singlePageBadgeLabel.textContent()).trim() === `${SOURCE_TITLE} · PDF · p. 12`, await singlePageBadgeLabel.textContent());
      const rangeBadge = rowTitled(PAGE_RANGE_ROW_TITLE).locator('.source-badge');
      check('rows: badge shows a page range', (await rangeBadge.innerText()).includes('pp. 12–13'), await rangeBadge.innerText());
      check('rows: badge is outside the open button', await singlePageBadge.evaluate((element) => !element.closest('.list-row__body')));
      check('rows: own notes carry no badge', await rowTitled(OWN_NOTE_TITLE).locator('.source-badge').count() === 0);
      await shot('notebox-source-rows');
    });

    const chooseProvenance = async (label) => {
      await page.getByRole('button', { name: /^Filters/ }).filter({ visible: true }).first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await page.getByRole('dialog').getByLabel('Show').selectOption({ label });
      if (label === 'Sources') await shot('notebox-filters-sources');
      await page.getByRole('dialog').getByRole('button', { name: 'Done' }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
    };

    await step('notebox-provenance-filter', async () => {
      await chooseProvenance('Sources');
      const sourceTitles = await shownRowTitles();
      check('filter: Sources lists only the imported sections', sourceTitles.length === IMPORTED_SECTION_COUNT && sourceTitles.includes(SINGLE_PAGE_ROW_TITLE), sourceTitles.join(' | '));
      await chooseProvenance('My notes');
      const ownTitles = await shownRowTitles();
      check('filter: My notes leaves the sources out', ownTitles.length > 0 && !ownTitles.includes(SINGLE_PAGE_ROW_TITLE) && ownTitles.includes(OWN_NOTE_TITLE), ownTitles.join(' | '));
      await shot('notebox-my-notes');
      await chooseProvenance('All notes');
    });

    await step('badge-lists-source', async () => {
      await rowTitled(PAGE_RANGE_ROW_TITLE).locator('.source-badge').click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      const titles = await shownRowTitles();
      check('badge: lists everything from the source', titles.length === IMPORTED_SECTION_COUNT, titles.join(' | '));
      check('badge: chip names the source', await sourceFilterChip().isVisible());
      await shot('notebox-one-source');
      await sourceFilterChip().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
    });

    await step('editor-source-badge', async () => {
      await openRow(PAGE_RANGE_ROW_TITLE);
      check('editor: the page range is kept', await shownSourceLabel() === `${SOURCE_TITLE} · PDF · pp. 12–13`, await shownSourceLabel());
      await context.goBack();

      await openRow(SINGLE_PAGE_ROW_TITLE);
      check('editor: the excerpt opens in Read', await page.locator('.editor-read-body').isVisible() && await page.locator('.lexical-content-editable').count() === 0);
      check('editor: Details is closed', await detailsAreOpen() === 'false');
      check('editor: the source and page show with Details closed', await shownSourceLabel() === `${SOURCE_TITLE} · PDF · p. 12`, await shownSourceLabel());
      check('editor: nothing scrolls sideways', await page.locator('.editor-content').evaluate((content) => content.scrollWidth <= content.clientWidth));
      check('editor: no linked notes yet', await myNotesHeading().count() === 0);
      await shot('editor-source');
      await context.switchNoteMode('Edit');
      check('editor: Edit keeps the source on show', await shownSourceLabel() === `${SOURCE_TITLE} · PDF · p. 12`);
      await shot('editor-source-edit');
      await page.locator('.editor-source-line .source-badge').first().click();
      await settle();
      await expectViewRendered('Notebox from editor badge', pageHeaderTitled('Notebox'));
      const titles = await shownRowTitles();
      check('editor badge: opens the Notebox on the source', titles.length === IMPORTED_SECTION_COUNT, titles.join(' | '));
    });

    await step('add-my-note', async () => {
      await openRow(SINGLE_PAGE_ROW_TITLE);
      // Left as it was started, the note is not kept.
      await addMyNoteButton().click();
      await newNoteBody().waitFor({ state: 'visible' });
      await settle();
      await context.goBack();
      await page.locator('.editor-read-body').waitFor({ state: 'visible' });
      await settle();
      check('annotation: an untouched one is discarded', (await context.mockState()).trashedNoteIds.length === 1 && await myNotesHeading().count() === 0);

      await addMyNoteButton().click();
      await newNoteBody().waitFor({ state: 'visible' });
      await settle();
      await page.keyboard.type(ANNOTATION_TEXT);
      await shot('annotation-writing');
      await context.goBack();
      await myNotesHeading().waitFor({ state: 'visible' });
      check('excerpt: counts the linked idea', (await myNotesHeading().innerText()).trim() === 'My notes · 1 linked idea', await myNotesHeading().innerText());
      check('excerpt: shows what the writer thought', (await myNotesSection().locator('.list-row').innerText()).includes(ANNOTATION_TEXT));
      const annotation = await page.evaluate(() => {
        const state = window.__E2E_MOCK_STATE;
        return state.noteById(state.createdNoteIds.at(-1));
      });
      check('annotation: one line citing the excerpt, then the thought',
        annotation.body.startsWith(`On [${SINGLE_PAGE_CITATION}](syllepsis://note/`) && annotation.body.endsWith(`): ${ANNOTATION_TEXT}`), annotation.body);
      check('annotation: carries no source and no categories', !annotation.metadata.origin?.source && annotation.categories.length === 0);
      await shot('excerpt-my-notes');
      await context.goBack();
    });

    await step('my-note-leads-back', async () => {
      await navigate('Notebox');
      // Still narrowed to the source by the editor's badge.
      await sourceFilterChip().click();
      await chooseProvenance('My notes');
      const ownTitles = await shownRowTitles();
      const annotationRow = page.locator('.list-row').filter({ hasText: ANNOTATION_TEXT }).first();
      check('my notes: lists the annotation, not the excerpt', await annotationRow.count() === 1 && !ownTitles.includes(SINGLE_PAGE_ROW_TITLE), ownTitles.join(' | '));
      await shot('notebox-my-annotation');
      await annotationRow.locator('.list-row__body').click();
      await newNoteBody().waitFor({ state: 'visible' });
      check('annotation: carries no source line', await page.locator('.editor-source-line').count() === 0);
      await context.switchNoteMode('Read');
      await page.locator('.editor-read-body').getByText(SINGLE_PAGE_CITATION).click();
      await sourceLabel().waitFor({ state: 'visible' });
      check('citation: reopens the excerpt, in Read', await shownSourceLabel() === `${SOURCE_TITLE} · PDF · p. 12`
        && (await page.locator('.editor-read-body').innerText()).includes('Spectral notches'));
      await context.goBack();
      check('citation: Back returns to the annotation', (await page.locator('.editor-read-body').innerText()).includes(ANNOTATION_TEXT));
      await context.goBack();
      await expectViewRendered('Notebox after the citation', pageHeaderTitled('Notebox'));
      await chooseProvenance('All notes');
    });

    await step('search-source-filter', async () => {
      // "angle" matches the imported section and the writer's own journal (Trials 14 and 17).
      await context.runSearch('angle');
      await expectViewRendered('Search', page.locator('input.search-input'));
      const hitRow = (title) => page.locator('.sv-hit-row').filter({ has: page.locator('.list-row__title', { hasText: title }) });
      check('search: a source hit shows its badge', await hitRow(SINGLE_PAGE_ROW_TITLE).locator('.source-badge').count() === 1);
      await shot('search-source-badge');
      await page.locator('.sv-filter-toggle').first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      const filtersDialog = page.getByRole('dialog', { name: 'Search filters' });
      await filtersDialog.getByLabel('Show').selectOption({ label: 'My notes' });
      await filtersDialog.getByRole('button', { name: 'Done' }).click();
      await settle();
      check('search: My notes leaves the source hit out', await hitRow(SINGLE_PAGE_ROW_TITLE).count() === 0);
      check('search: My notes keeps the journal', await page.locator('.sv-hit-row').count() > 0);
      await shot('search-my-notes');
    });

    await step('keep-as-reference', async () => {
      await navigate('Note Import');
      await page.getByRole('button', { name: 'Choose PDF import' }).click();
      await page.getByRole('button', { name: `Import ${IMPORTED_SECTION_COUNT} notes` }).and(page.locator(':enabled')).waitFor({ state: 'visible' });
      await page.getByLabel('Source title').fill(LONG_SOURCE_TITLE);
      const keepSwitch = page.getByRole('switch', { name: 'Keep all as reference' });
      check('reference: off until chosen', !(await keepSwitch.isChecked()));
      await keepSwitch.click();
      check('reference: says what will happen', await page.getByText(`${IMPORTED_SECTION_COUNT} notes will stay outside the manuscript.`).isVisible());
      await keepSwitch.scrollIntoViewIfNeeded();
      await shot('keep-as-reference');
      const placementSelect = page.getByRole('combobox', { name: 'Placement', exact: true });
      await placementSelect.selectOption('after_note');
      check('reference: unavailable with a placement', await keepSwitch.isDisabled() && !(await keepSwitch.isChecked()));
      await shot('keep-as-reference-unavailable');
      await placementSelect.selectOption('unsorted');
      await page.getByRole('button', { name: `Import ${IMPORTED_SECTION_COUNT} notes` }).click();
      await page.getByText(`Imported ${IMPORTED_SECTION_COUNT} notes`).waitFor({ state: 'visible' });
      const importedStates = await page.evaluate((count) => {
        const state = window.__E2E_MOCK_STATE;
        return state.createdNoteIds.slice(-count).map((id) => Boolean(state.noteById(id).metadata.lifecycle?.reference_only));
      }, IMPORTED_SECTION_COUNT);
      check('reference: every note stays outside the manuscript', importedStates.length === IMPORTED_SECTION_COUNT && importedStates.every(Boolean));
      await shot('keep-as-reference-done');

      // The sidebar filter left by earlier steps is All notes; the newest import is listed first.
      await navigate('Notebox');
      await openRow(SINGLE_PAGE_ROW_TITLE);
      const pages = page.locator('.editor-source-line .source-badge__pages').first();
      check('long title: the page stays readable', (await pages.textContent()).endsWith('p. 12') && await pages.evaluate((element) => {
        const { left, right } = element.getBoundingClientRect();
        return left >= 0 && right <= window.innerWidth && element.scrollWidth <= element.clientWidth;
      }));
      await shot('editor-long-source-title');
    });
  },
};
