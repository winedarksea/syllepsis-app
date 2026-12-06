// User-facing text for the category privacy split (decision 8), shared by the badge, the
// category toggles and their tests.

export function hiddenByCategoryLabel(categoryNames: string[]): string {
  const tags = categoryNames.map((name) => `#${name}`).join(', ');
  return `Hidden by ${categoryNames.length === 1 ? 'category' : 'categories'} ${tags}`;
}

export function hideTaggedNotesConfirmMessage(categoryName: string, noteCount: number): string {
  const notes = `${noteCount} note${noteCount === 1 ? '' : 's'}`;
  return `Hide ${notes} tagged #${categoryName} (including its subcategories)? `
    + 'They leave default views, the book, the graph, exports and the local API until you turn this off. '
    + 'Nothing is deleted.';
}
