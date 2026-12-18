// "Search in Analysis" from the category page: Search opens with an empty, focused query, the
// category as a removable chip and a hint saying where typing searches; results stay in the
// category until the chip is removed; the next plain visit to Search is unfiltered.

const BOOK_NAME = 'Sound localization';
const CATEGORY = 'Analysis';
const CATEGORY_NAME = 'analysis';
// Matches notes inside Analysis and outside it (the journal and "Response method").
const QUERY = 'elevation';
const OUTSIDE_CATEGORY_TITLE = 'Response method';

export default {
  name: 'search-in-category',
  description: 'Search in a category: opens filtered and focused, chip removable, consumed once',
  async run(context) {
    const { page, shot, step, check, settle, navigate, expectViewRendered, pageHeaderTitled, searchInput } = context;
    const categoryChip = () => page.getByRole('button', { name: `Remove filter: #${CATEGORY_NAME}` });
    const hint = () => page.getByText(`Type to search in ${CATEGORY}.`);
    const rows = () => page.locator('.sv-hit-row');
    const rowTitles = () => page.locator('.sv-hit-row .list-row__title').allInnerTexts();
    const overflowsSideways = () => page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    await context.openBookFromPicker(BOOK_NAME);

    await step('category-header-offers-search', async () => {
      await navigate(CATEGORY);
      await expectViewRendered('category', pageHeaderTitled(CATEGORY));
      check('header: search button shown', await page.getByRole('button', { name: `Search in ${CATEGORY}` }).isVisible());
      check('header: no sideways scroll', !(await overflowsSideways()));
      await shot('category-header');
    });

    await step('opens-filtered-and-focused', async () => {
      await page.getByRole('button', { name: `Search in ${CATEGORY}` }).click();
      await expectViewRendered('Search', searchInput());
      check('search: query is empty', (await searchInput().inputValue()) === '');
      check('search: query has focus', await searchInput().evaluate((input) => document.activeElement === input));
      check('search: category chip shown', await categoryChip().isVisible());
      check('search: hint names the category', await hint().isVisible());
      await shot('filtered-empty');
    });

    await step('results-stay-in-category', async () => {
      await searchInput().fill(QUERY);
      await rows().first().waitFor({ state: 'visible' });
      await settle();
      const titles = await rowTitles();
      check('filtered: no note from outside the category', !titles.includes(OUTSIDE_CATEGORY_TITLE), titles.join(' | '));
      await shot('filtered-results');
      await categoryChip().click();
      await page.locator('.sv-hit-row', { hasText: OUTSIDE_CATEGORY_TITLE }).waitFor({ state: 'visible' });
      check('unfiltered: chip removed', await categoryChip().count() === 0);
    });

    await step('next-visit-unfiltered', async () => {
      await navigate(CATEGORY);
      await expectViewRendered('category', pageHeaderTitled(CATEGORY));
      await navigate('Search');
      await expectViewRendered('Search', searchInput());
      check('next visit: no category chip', await categoryChip().count() === 0);
      check('next visit: no category hint', await hint().count() === 0);
    });
  },
};
