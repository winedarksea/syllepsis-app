// "Add my note" and "Copy citation" on an imported excerpt. The writer's thought goes into a note of
// its own that cites the excerpt, so it is never mixed into quoted text and counts as their own
// writing. The note starts with no source and no categories of the excerpt's.

import { copyTextToClipboard } from '../lib/clipboard';
import { createNoteAndOpenEditor } from '../lib/createNoteAndOpenEditor';
import { noteLinkMarkdown } from '../lib/noteLinks';
import { sourceCitationText } from '../lib/noteSource';
import { useStore } from '../lib/store';
import { showErrorToast, showToast } from '../lib/toastStore';
import type { CategoryListing, NoteDto, SourceOrigin } from '../types';

export function excerptCitationMarkdown(excerpt: Pick<NoteDto, 'id'>, source: SourceOrigin): string {
  return noteLinkMarkdown(sourceCitationText(source), excerpt.id);
}

/** "On [Chen et al., p. 12](…): ", with the caret after it. The thought shares the citation's line
 * so that an untitled annotation's label, and its excerpt among the backlinks, both show it. */
export function annotationStartingBody(excerpt: Pick<NoteDto, 'id'>, source: SourceOrigin): string {
  return `On ${excerptCitationMarkdown(excerpt, source)}: `;
}

function categoryOrAncestorIsPrivate(name: string, declaredCategories: readonly CategoryListing[]): boolean {
  const categoriesByName = new Map(declaredCategories.map((category) => [category.name, category]));
  const visited = new Set<string>();
  let current = categoriesByName.get(name);
  while (current && !visited.has(current.name)) {
    if (current.hidden_in_lists || current.hide_tagged_notes || current.exclude_from_search || current.exclude_from_publish) return true;
    visited.add(current.name);
    current = current.parent ? categoriesByName.get(current.parent) : undefined;
  }
  return false;
}

/** The excerpt's categories that hide it or keep it out of search or publishing. */
export function privateCategoriesOf(
  excerpt: Pick<NoteDto, 'categories' | 'hidden_by_categories'>, declaredCategories: readonly CategoryListing[],
): string[] {
  return excerpt.categories.filter((name) => (
    excerpt.hidden_by_categories?.includes(name) || categoryOrAncestorIsPrivate(name, declaredCategories)
  ));
}

export function privateCategoriesNotCopiedMessage(categoryNames: readonly string[]): string {
  const tags = categoryNames.map((name) => `#${name}`).join(', ');
  return `Your note is not in the excerpt's private ${categoryNames.length === 1 ? 'category' : 'categories'} ${tags}. `
    + 'Add it yourself if this note should be private too.';
}

export async function addOwnNoteOnExcerpt(excerpt: NoteDto, source: SourceOrigin): Promise<void> {
  const privateCategories = privateCategoriesOf(excerpt, useStore.getState().categories);
  try {
    await createNoteAndOpenEditor('note', { body: annotationStartingBody(excerpt, source) });
  } catch (error) {
    showErrorToast(error, 'Could not create your note');
    return;
  }
  if (privateCategories.length > 0) showToast({ kind: 'info', message: privateCategoriesNotCopiedMessage(privateCategories) });
}

export async function copyExcerptCitation(excerpt: Pick<NoteDto, 'id'>, source: SourceOrigin): Promise<void> {
  const copied = await copyTextToClipboard(excerptCitationMarkdown(excerpt, source));
  showToast(copied
    ? { kind: 'success', message: `Copied a citation of ${sourceCitationText(source)}. Paste it into any note.` }
    : { kind: 'error', message: 'Could not copy the citation. This device did not allow access to the clipboard.' });
}
