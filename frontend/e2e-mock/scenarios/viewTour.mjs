// Screenshot tour of every view in "House Notes": the visual baseline for a design review.
// Each step asserts that its view rendered (a known header or element, app still mounted); the
// per-feature scenarios assert behaviour.
import { SETTLE_TIMINGS_MILLISECONDS } from '../runner/settleTimings.mjs';

// Each tool view's render marker: its PageHeader title, or (Style Cards, whose two-pane layout
// has its own toolbar instead of a PageHeader) its root element.
const SIDEBAR_TOOL_VIEWS = [
  { label: 'Worlds', screenshotName: '60-worlds', headerTitle: 'Worlds' },
  { label: 'Note Import', screenshotName: '61-import', headerTitle: 'Note Import' },
  { label: 'Duplicate Review', screenshotName: '62-duplicates', headerTitle: 'Duplicate review' },
  { label: 'Statistics', screenshotName: '63-stats', headerTitle: 'Book Statistics' },
  { label: 'Diagnostics', screenshotName: '64-diagnostics', headerTitle: 'Diagnostics' },
  { label: 'Packs', screenshotName: '65-packs', headerTitle: 'Knowledge Packs' },
  { label: 'Style Cards', screenshotName: '66-style-cards', markerSelector: '.sc-root' },
  { label: 'Trash', screenshotName: '67-trash', headerTitle: 'Trash' },
];
const READ_SCROLL_PIXELS = 900;
const BOOK_NAME = 'House Notes';

export default {
  name: 'view-tour',
  description: 'Screenshots of every view and editor panel in the House Notes book',
  async run(context) {
    const { page, shot, step, check, isPhone, navigate, settle, expectViewRendered, pageHeaderTitled } = context;

    await step('book-picker', async () => {
      await expectViewRendered('book picker', page.getByText(BOOK_NAME, { exact: true }));
      await shot('00-book-picker');
    });
    await context.openBookFromPicker(BOOK_NAME);

    await step('notebox', async () => {
      await expectViewRendered('Notebox', pageHeaderTitled('Notebox'));
      await shot('01-notebox');
      await page.getByRole('button', { name: /Filters/ }).first().click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('02-notebox-filters');
      await page.keyboard.press('Escape');
    });

    await step('sidebar', async () => {
      await context.openDrawer();
      await expectViewRendered('sidebar', page.locator('.sidebar').getByText('Book View', { exact: true }));
      await shot('04-sidebar');
      check('sidebar: the book name is the switcher',
        await page.getByRole('button', { name: `Switch book (open: ${BOOK_NAME})` }).count() === 1);
      await context.closeDrawer();
      if (!isPhone) {
        await page.locator('.sidebar button[aria-label="Create another type"]').click();
        await expectViewRendered('new menu', page.locator('.sidebar .new-note-menu__popover'));
        await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
        await shot('05-new-menu');
        await page.keyboard.press('Escape');
      }
    });

    await step('notebox-new-menu', async () => {
      // The Notebox header carries the same New note menu as the sidebar.
      await page.locator('.notebox-header button[aria-label="Create another type"]').click();
      await expectViewRendered('Notebox new menu', page.locator('.notebox-header .new-note-menu__popover'));
      check('notebox: new menu offers the sidebar types',
        await page.locator('.notebox-header [role="menuitem"]').filter({ hasText: 'New to-do' }).count() === 1);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
      await shot('03-notebox-new-menu');
      await page.keyboard.press('Escape');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    });

    if (isPhone) {
      await step('phone-search-without-drawer', async () => {
        await page.getByRole('button', { name: 'Open search' }).click();
        await settle();
        await expectViewRendered('Search from the header', context.searchInput());
        check('phone search: drawer stayed closed', await page.locator('.sidebar.mobile-open').count() === 0);
        await navigate('Notebox');
      });
    }

    await step('book-view', async () => {
      await navigate('Book View');
      await expectViewRendered('Book View', pageHeaderTitled(BOOK_NAME));
      await shot('10-book');
      await page.mouse.wheel(0, READ_SCROLL_PIXELS);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await shot('11-book-scrolled');
    });

    await step('category', async () => {
      await navigate('Building Envelope');
      await expectViewRendered('category', pageHeaderTitled('Building Envelope'));
      await shot('30-category');
      await context.openListRow('Passive house fundamentals');
      check('category: note opens in the editor', await page.locator('.editor-header').count() > 0);
    });

    await step('note-read', async () => {
      await context.switchNoteMode('Read');
      await expectViewRendered('note in Read', page.locator('.editor-read-wrap'));
      check('note-read: no editable body in Read', await page.locator('[contenteditable="true"]').count() === 0);
      await shot('20-note-read');
      await page.mouse.wheel(0, READ_SCROLL_PIXELS);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await shot('20b-note-read-scrolled');
      await page.mouse.wheel(0, -READ_SCROLL_PIXELS);
    });

    await step('note-edit', async () => {
      await context.switchNoteMode('Edit');
      await expectViewRendered('note in Edit', page.locator('[contenteditable="true"]'));
      await shot('21-note-edit');
    });

    await step('editor-more-menu', async () => {
      await context.openMoreEditorActions();
      check('editor: More menu opens', await page.getByRole('menu', { name: 'Editor actions' }).isVisible());
      await shot('23-editor-more-menu');
      await page.keyboard.press('Escape');
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterMenu);
    });

    await step('note-details', async () => {
      await context.runEditorAction(/^Details/);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      await expectViewRendered('note details', page.locator('.meta-panel'));
      await shot('24-note-details');
      await shot('24b-note-details-full', { fullPage: true });
      await context.runEditorAction(/^(Hide details|Details)/);
    });

    await step('related-notes', async () => {
      if (!isPhone) {
        // Wide editors list related notes in the editor rail instead of the strip under the note.
        await expectViewRendered('related notes', page.locator('.editor-rail-section--related .editor-rail-row'));
        await shot('26-related-notes');
        return;
      }
      const relatedToggle = page.getByText(/related notes/i).first();
      await relatedToggle.click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPanelToggle);
      await expectViewRendered('related notes', page.locator('.rc-card'));
      await shot('26-related-notes');
      await relatedToggle.click();
    });

    await step('commentary', async () => {
      await context.runEditorAction(/^(Open commentary|Commentary)/);
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterPanelToggle);
      await expectViewRendered('commentary', page.locator('.commentary-panel'));
      await shot('27-commentary');
      // The phone sheet ignores Escape; its close button works on both layouts.
      await page.getByRole('button', { name: 'Close commentary' }).click();
    });

    // Phones hide the navigation drawer button while a note is open.
    await step('leave-editor', () => context.goBack());

    await step('todo-note', async () => {
      await navigate('Notebox');
      await expectViewRendered('Notebox after leaving the editor', pageHeaderTitled('Notebox'));
      await context.openListRow('Compare window quotes');
      await expectViewRendered('to-do note', page.locator('.editor-header'));
      await shot('28-todo-note');
      await context.goBack();
    });

    await step('search', async () => {
      await navigate('Search');
      await expectViewRendered('Search', context.searchInput());
      await shot('40-search-empty');
      await context.searchInput().fill('insulation');
      await context.searchInput().press('Enter');
      await settle();
      await shot('41-search-results');
      check('search: literal hits listed', await page.locator('.list-row').count() > 0);
    });

    await step('tasks', async () => {
      await navigate('Tasks');
      await expectViewRendered('Tasks', pageHeaderTitled('Tasks'));
      check('tasks: board shows the active to-do', await context.taskBoardColumn('In-Progress').getByText('Compare window quotes').count() > 0);
      await shot('45-tasks-board');
      await context.selectTaskBoardColumn('In-Progress');
      if (isPhone) await shot('45b-tasks-in-progress');
      await page.getByRole('button', { name: 'List', exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
      check('tasks: list groups by status', await page.locator('.task-list__group-heading', { hasText: 'In progress' }).count() > 0);
      await shot('46-tasks-list');
      await page.getByRole('button', { name: 'Board', exact: true }).click();
      await settle(SETTLE_TIMINGS_MILLISECONDS.afterListReflow);
    });

    await step('graph', async () => {
      await navigate('Graph');
      await expectViewRendered('Graph', page.locator('.gv-canvas svg'));
      await shot('50-graph');
      check('graph: no Kanban mode left', await page.locator('.gv-mode-segments button, .gv-mode-select option', { hasText: 'Kanban' }).count() === 0);
      await context.selectGraphMode('timeline', 'Timeline');
      await expectViewRendered('Timeline', page.locator('.tl-canvas svg'));
      await shot('52-timeline');
    });

    for (const { label, screenshotName, headerTitle, markerSelector } of SIDEBAR_TOOL_VIEWS) {
      await step(screenshotName, async () => {
        await navigate(label);
        await expectViewRendered(label, headerTitle ? pageHeaderTitled(headerTitle) : page.locator(markerSelector));
        await shot(screenshotName);
      });
    }

    await step('settings', async () => {
      await context.openDrawer();
      await page.locator('.sidebar button[title="Settings"]').first().click();
      await settle();
      await expectViewRendered('Settings', pageHeaderTitled('Settings'));
      await shot('70-settings');
    });
  },
};
