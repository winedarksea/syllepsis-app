// The source half of plan scenario 6: import a PDF as a source (the mocked plugin's preview carries
// page ranges), then see the source in the Notebox (row badges with pages, the "Sources / My notes"
// filter, the badge listing one source), in the editor heading and on Search rows.

import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

const SOURCE_TITLE = 'Chen et al.';
/** The mocked PDF yields four sections; the second sits on page 12, the third on pages 12–13. */
const IMPORTED_SECTION_COUNT = 4;
const SINGLE_PAGE_ROW_TITLE = 'Mounting angle and elevation cues';
const PAGE_RANGE_ROW_TITLE = 'Head shadow at high frequencies';
const OWN_NOTE_TITLE = 'Blauert — Spatial Hearing';

export default {
  name: 'source-import',
  description: 'Import a PDF as a source: page ranges on rows, Sources / My notes filter, source badge',
  async run(context) {
    const { page, shot, step, check, navigate, settle, expectViewRendered, pageHeaderTitled } = context;
    await context.openBookFromPicker('Sound localization');
    const rowTitled = (title) => page.locator('.list-row').filter({ has: page.locator('.list-row__title', { hasText: title }) }).first();
    const shownRowTitles = () => page.locator('.list-row__title').allInnerTexts();

    await step('import-as-source', async () => {
      await navigate('Note Import');
      await expectViewRendered('Note Import', pageHeaderTitled('Note Import'));
      await page.locator('.ti-field-row select').selectOption('pdf-import');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await page.getByRole('button', { name: 'Choose PDF import' }).click();
      await page.locator('.ti-preview-item').first().waitFor({ state: 'visible' });
      const pageLabels = await page.locator('.ti-item-pages').allInnerTexts();
      check('preview: items show their pages', pageLabels.includes('p. 12') && pageLabels.includes('pp. 12–13'), pageLabels.join(', '));

      await page.getByRole('checkbox', { name: 'Import as source' }).check();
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
      check('rows: badge shows title, kind and page', (await singlePageBadgeLabel.innerText()).trim() === `${SOURCE_TITLE} · PDF · p. 12`, await singlePageBadgeLabel.innerText());
      const rangeBadge = rowTitled(PAGE_RANGE_ROW_TITLE).locator('.source-badge');
      check('rows: badge shows a page range', (await rangeBadge.innerText()).includes('pp. 12–13'), await rangeBadge.innerText());
      check('rows: badge is outside the open button', await singlePageBadge.evaluate((element) => !element.closest('.list-row__body')));
      check('rows: own notes carry no badge', await rowTitled(OWN_NOTE_TITLE).locator('.source-badge').count() === 0);
      await shot('notebox-source-rows');
    });

    const chooseProvenance = async (label) => {
      await page.locator('.notebox-filters-trigger').first().click();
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
      const chip = page.getByRole('button', { name: `Remove filter: notes from ${SOURCE_TITLE}` });
      check('badge: chip names the source', await chip.isVisible());
      await shot('notebox-one-source');
      await chip.click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
    });

    await step('editor-source-badge', async () => {
      await rowTitled(SINGLE_PAGE_ROW_TITLE).locator('.list-row__body').click();
      await settle();
      const badge = page.locator('.editor-source-line .source-badge:visible').first();
      await badge.waitFor({ state: 'visible' });
      const badgeLabel = await badge.locator('.source-badge__label').innerText();
      check('editor: heading shows the source and page', badgeLabel.trim() === `${SOURCE_TITLE} · PDF · p. 12`, badgeLabel);
      await shot('editor-source');
      await badge.click();
      await settle();
      await expectViewRendered('Notebox from editor badge', pageHeaderTitled('Notebox'));
      const titles = await shownRowTitles();
      check('editor badge: opens the Notebox on the source', titles.length === IMPORTED_SECTION_COUNT, titles.join(' | '));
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
  },
};
