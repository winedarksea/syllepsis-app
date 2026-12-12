// Screenshot tour of every view in "House Notes": the visual baseline for a design review.
// Checks only that each view opens; the per-feature scenarios assert behaviour.

const SIDEBAR_TOOL_VIEWS = [
  ['Worlds', '60-worlds'], ['Note Import', '61-import'], ['Duplicate Review', '62-duplicates'],
  ['Statistics', '63-stats'], ['Diagnostics', '64-diagnostics'], ['Packs', '65-packs'],
  ['Style Cards', '66-style-cards'], ['Trash', '67-trash'],
];
const READ_SCROLL_PIXELS = 900;

export default {
  name: 'view-tour',
  description: 'Screenshots of every view and editor panel in the House Notes book',
  async run(context) {
    const { page, shot, step, check, isPhone, navigate, settle } = context;

    await shot('00-book-picker');
    await context.openBookFromPicker('House Notes');

    await step('notebox', async () => {
      await shot('01-notebox');
      await page.getByRole('button', { name: /Filters/ }).first().click();
      await settle(300);
      await shot('02-notebox-filters');
      await page.keyboard.press('Escape');
    });

    await step('sidebar', async () => {
      await context.openDrawer();
      await shot('04-sidebar');
      await context.closeDrawer();
      if (!isPhone) {
        await page.locator('button[aria-label="Create another type"]').click();
        await settle(300);
        await shot('05-new-menu');
        await page.keyboard.press('Escape');
      }
    });

    await step('book-view', async () => {
      await navigate('Book View');
      await shot('10-book');
      await page.mouse.wheel(0, READ_SCROLL_PIXELS);
      await settle(400);
      await shot('11-book-scrolled');
    });

    await step('category', async () => {
      await navigate('Building Envelope');
      await shot('30-category');
      await context.openListRow('Passive house fundamentals');
      check('category: note opens in the editor', await page.locator('.editor-header').count() > 0);
    });

    await step('note-read', async () => {
      await context.switchNoteMode('Read');
      await shot('20-note-read');
      await page.mouse.wheel(0, READ_SCROLL_PIXELS);
      await settle(400);
      await shot('20b-note-read-scrolled');
      await page.mouse.wheel(0, -READ_SCROLL_PIXELS);
    });

    await step('note-edit', async () => {
      await context.switchNoteMode('Edit');
      await shot('21-note-edit');
    });

    await step('editor-more-menu', async () => {
      await context.openMoreEditorActions();
      check('editor: More menu opens', await page.getByRole('menu', { name: 'Editor actions' }).isVisible());
      await shot('23-editor-more-menu');
      await page.keyboard.press('Escape');
      await settle(300);
    });

    await step('note-details', async () => {
      await context.runEditorAction(/^Details/);
      await settle(400);
      await shot('24-note-details');
      await shot('24b-note-details-full', { fullPage: true });
      await context.runEditorAction(/^(Hide details|Details)/);
    });

    await step('related-notes', async () => {
      const relatedToggle = page.getByText(/related notes/i).first();
      await relatedToggle.click();
      await settle(500);
      await shot('26-related-notes');
      await relatedToggle.click();
    });

    await step('commentary', async () => {
      await context.runEditorAction(/^(Open commentary|Commentary)/);
      await settle(500);
      await shot('27-commentary');
      // The phone sheet ignores Escape; its close button works on both layouts.
      await page.getByRole('button', { name: 'Close commentary' }).click();
    });

    // Phones hide the navigation drawer button while a note is open.
    await step('leave-editor', () => context.goBack());

    await step('todo-note', async () => {
      await navigate('Notebox');
      await context.openListRow('Compare window quotes');
      await shot('28-todo-note');
      await context.goBack();
    });

    await step('search', async () => {
      await navigate('Search');
      await shot('40-search-empty');
      await context.searchInput().fill('insulation');
      await context.searchInput().press('Enter');
      await settle();
      await shot('41-search-results');
      check('search: literal hits listed', await page.locator('.list-row').count() > 0);
    });

    await step('graph', async () => {
      await navigate('Graph');
      await shot('50-graph');
      await context.selectGraphMode('kanban', 'Kanban');
      check('graph: Kanban board shown', await page.locator('.kb-board').count() > 0);
      await shot('51-kanban');
      await context.selectKanbanSection('In-Progress');
      if (isPhone) await shot('51b-kanban-in-progress');
      await context.selectGraphMode('timeline', 'Timeline');
      await shot('52-timeline');
    });

    for (const [label, screenshotName] of SIDEBAR_TOOL_VIEWS) {
      await step(screenshotName, async () => {
        await navigate(label);
        await shot(screenshotName);
      });
    }

    await step('settings', async () => {
      await context.openDrawer();
      await page.locator('.sidebar button[title="Settings"]').first().click();
      await settle();
      await shot('70-settings');
    });
  },
};
