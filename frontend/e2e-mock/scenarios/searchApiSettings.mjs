// Settings → Local Search API: the MCP tools are listed from the catalogue, the panel says what
// the open book serves, and a sample query shows the hit (with its passage) clients would get.

import { JOURNAL_NOTE_TITLE, MOUNTING_ANGLE_PHRASE } from '../fixtures/books/soundLocalizationBook.js';

// server/mcp_catalogue.rs TOOL_NAMES.
const CATALOGUE_TOOL_COUNT = 10;
const FIRST_CATALOGUE_TOOL = 'search';

export default {
  name: 'search-api-settings',
  description: 'Settings search API panel: tool catalogue, visible notes, sample result',
  async run(context) {
    const { page, shot, step, check, settle, expectViewRendered, pageHeaderTitled } = context;
    await context.openBookFromPicker('Sound localization');

    await step('open-search-api-panel', async () => {
      await context.openDrawer();
      await page.locator('.sidebar button[title="Settings"]').first().click();
      await settle();
      await expectViewRendered('Settings', pageHeaderTitled('Settings'));
      await page.getByRole('button', { name: /Local Search API/ }).click();
      const toolList = page.getByRole('list', { name: 'MCP tools' });
      await toolList.waitFor({ state: 'visible' });
      const toolNames = await toolList.locator('.sv-api-tools__name').allInnerTexts();
      check('search api: every catalogue tool listed', toolNames.length === CATALOGUE_TOOL_COUNT, toolNames.join(', '));
      check('search api: search tool first', toolNames[0] === FIRST_CATALOGUE_TOOL, toolNames[0]);
      const visibility = await page.locator('.sv-api-visibility').innerText();
      check('search api: names the open book', visibility.includes('Sound localization'), visibility);
      await shot('search-api-panel');
    });

    await step('sample-result', async () => {
      await page.getByRole('searchbox', { name: 'Sample query' }).fill(MOUNTING_ANGLE_PHRASE);
      await page.getByRole('button', { name: 'Run sample' }).click();
      const hitCard = page.locator('.sv-api-sample-hit');
      await hitCard.waitFor({ state: 'visible' });
      const hitTitle = await hitCard.locator('.sv-api-sample-hit__title').innerText();
      check('search api: sample hit is the journal', hitTitle === JOURNAL_NOTE_TITLE, hitTitle);
      const passage = await hitCard.locator('.sv-api-sample-hit__passage').innerText();
      check('search api: sample hit shows its matching passage', passage.toLowerCase().includes(MOUNTING_ANGLE_PHRASE.toLowerCase()), passage);
      await hitCard.scrollIntoViewIfNeeded();
      await shot('search-api-sample');
    });

    await step('enable-api', async () => {
      await page.getByRole('switch').first().click();
      const token = page.locator('.sv-token').first();
      await token.waitFor({ state: 'visible' });
      check('search api: enabling shows the bearer token', (await token.innerText()).length > 0);
      await shot('search-api-enabled');
    });
  },
};
