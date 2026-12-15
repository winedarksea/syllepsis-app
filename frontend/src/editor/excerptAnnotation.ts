// "Add my note" and "Copy citation" on an imported excerpt. The writer's thought goes into a note of
// its own that cites the excerpt, so it is never mixed into quoted text and counts as their own
// writing. The note starts with no source and no categories of the excerpt's.

import { copyTextToClipboard } from '../lib/clipboard';
import { requestConfirmation } from '../lib/confirmDialogStore';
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

/** How the excerpt is kept private, by its own settings or a category's; empty when it is not. */
export function excerptPrivacyReasons(
  excerpt: Pick<NoteDto, 'categories' | 'hidden_by_categories' | 'metadata'>, declaredCategories: readonly CategoryListing[],
): string[] {
  const { hidden, exclude_from_search: notSearched, exclude_from_publish: notPublished } = excerpt.metadata.lifecycle ?? {};
  return [
    ...(hidden ? ['hidden'] : []),
    ...(notSearched ? ['kept out of search'] : []),
    ...(notPublished ? ['kept out of publishing'] : []),
    ...privateCategoriesOf(excerpt, declaredCategories).map((name) => `in #${name}`),
  ];
}

export function annotatePrivateExcerptPrompt(privacyReasons: readonly string[], source: SourceOrigin): string {
  return `This excerpt is private (${privacyReasons.join(', ')}). Your new note will name its source, `
    + `“${sourceCitationText(source)}”, and will not be private. You can make it private afterwards, under Privacy in its details.`;
}

/** The new note is an ordinary visible one that names the source, so on a private excerpt the
 * writer agrees to that before anything is written. */
export async function addOwnNoteOnExcerpt(excerpt: NoteDto, source: SourceOrigin): Promise<void> {
  const privacyReasons = excerptPrivacyReasons(excerpt, useStore.getState().categories);
  if (privacyReasons.length > 0 && !(await requestConfirmation({
    message: annotatePrivateExcerptPrompt(privacyReasons, source), confirmLabel: 'Create note',
  }))) return;
  try {
    await createNoteAndOpenEditor('note', { body: annotationStartingBody(excerpt, source) });
  } catch (error) {
    showErrorToast(error, 'Could not create your note');
  }
}

export async function copyExcerptCitation(excerpt: Pick<NoteDto, 'id'>, source: SourceOrigin): Promise<void> {
  const copied = await copyTextToClipboard(excerptCitationMarkdown(excerpt, source));
  showToast(copied
    ? { kind: 'success', message: `Copied a citation of ${sourceCitationText(source)}. Paste it into any note.` }
    : { kind: 'error', message: 'Could not copy the citation. This device did not allow access to the clipboard.' });
}
