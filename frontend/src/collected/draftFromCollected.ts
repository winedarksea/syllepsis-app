// "Draft with 3 links": one new note that links every collected note in order, written in a single
// create. It takes no category and no place in the book, and it is kept even if the writer leaves
// it as it is: it was made on purpose, unlike a stray empty note. Imported sources are listed apart
// from the writer's own notes, each with its page, so evidence is not mistaken for an idea.

import { createNoteAndOpenEditor } from '../lib/createNoteAndOpenEditor';
import { escapeNoteLinkText, noteLinkMarkdown } from '../lib/noteLinks';
import { citableNoteSourceOf, sourceCitationText } from '../lib/noteSource';
import { useStore } from '../lib/store';
import { showToast } from '../lib/toastStore';
import type { SourceOrigin } from '../types';
import { closeCollectedNotesPanel, useCollectedNotesStore } from './collectedNotesStore';
import { loadCollectedNotes, type CollectedNotesLoad, type LoadedCollectedNote } from './loadCollectedNotes';

const OWN_NOTES_ONLY_HEADING = '## Collected notes';
const OWN_NOTES_HEADING = '## My notes';
const SOURCES_HEADING = '## Sources';

/** A `#tag` after a space, as core reads one out of a body (markdown/dialect.rs CATEGORY_RE). */
const INLINE_TAG_MARK = /(\s)#(?=[A-Za-z0-9])/g;

/** Core files a note under every `#tag` in its body, link text included, so a title such as
 * "Wall #insulation" would put the draft in a category nobody chose. */
function withoutInlineTags(linkText: string): string {
  return linkText.replace(INLINE_TAG_MARK, '$1');
}

export function collectedLinkMarkdown({ label, title, note, passageTarget }: LoadedCollectedNote): string {
  return passageTarget?.kind === 'section'
    ? noteLinkMarkdown(withoutInlineTags(title), note.id, passageTarget.headingSlug)
    : noteLinkMarkdown(withoutInlineTags(label), note.id);
}

/** The link and where the text came from: "[Elevation cues](…) (Blauert, Spatial Hearing, p. 12)". */
function sourceLinkMarkdown(loaded: LoadedCollectedNote, source: SourceOrigin): string {
  return `${collectedLinkMarkdown(loaded)} (${escapeNoteLinkText(sourceCitationText(source))})`;
}

/** Starts with an empty line, where the caret goes; each link is a paragraph of its own, so there
 * is room to write between them too. */
export function collectedDraftBody(collected: readonly LoadedCollectedNote[]): string {
  const ownLinks: string[] = [];
  const sourceLinks: string[] = [];
  for (const loaded of collected) {
    const source = citableNoteSourceOf(loaded.note);
    if (source) sourceLinks.push(sourceLinkMarkdown(loaded, source));
    else ownLinks.push(collectedLinkMarkdown(loaded));
  }
  const blocks = sourceLinks.length === 0 ? [OWN_NOTES_ONLY_HEADING, ...ownLinks] : [
    ...(ownLinks.length > 0 ? [OWN_NOTES_HEADING, ...ownLinks] : []),
    SOURCES_HEADING, ...sourceLinks,
  ];
  return `\n${blocks.join('\n\n')}`;
}

export function linksPhrase(count: number): string {
  return count === 1 ? '1 link' : `${count} links`;
}

export function collectedNotesPhrase(count: number): string {
  return count === 1 ? '1 collected note' : `${count} collected notes`;
}

/** Checks every entry again and drafts from those still available. Resolves to the fresh check, and
 * writes nothing when it left none. The list stays until the writer clears it. */
export async function draftFromCollectedNotes(): Promise<CollectedNotesLoad> {
  const { entries, question } = useCollectedNotesStore.getState();
  const { book } = useStore.getState();
  const load = await loadCollectedNotes(entries);
  // Links into a book that closed meanwhile must not be written into the next one.
  if (load.available.length === 0 || useStore.getState().book?.path !== book?.path) return load;
  await createNoteAndOpenEditor('note', {
    title: question.trim(), body: collectedDraftBody(load.available), keepWhenUntouched: true, caretAt: 'start',
  });
  closeCollectedNotesPanel();
  if (load.leftOutKeys.length > 0) {
    showToast({
      kind: 'info',
      message: `Drafted with ${linksPhrase(load.available.length)}. Left out ${collectedNotesPhrase(load.leftOutKeys.length)} that can’t be used now.`,
    });
  }
  return load;
}
