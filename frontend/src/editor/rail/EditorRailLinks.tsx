// The rail's Links: "Linked from" (notes whose body links to or mentions this one, from core's
// note_backlinks) and "Links to" (read from this note's body as it is typed). Rows open a peek.
// A legacy `@<id>` mention has no link text, so its title comes from the book's title list, read
// only when the body holds such a mention.

import { useEffect, useMemo } from 'react';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import { showToast } from '../../lib/toastStore';
import { displayTitle } from '../../lib/utils';
import type { SecondaryLoadQueue } from '../useDeferredNoteSecondaryLoads';
import { useLazyNoteTitles } from '../useLazyNoteTitles';
import { LOCKED_NOTE_RAIL_NOTICE } from './editorRailConfig';
import { EditorRailSection } from './EditorRailSection';
import { noteOutgoingLinks, noteReferenceUlid, type NoteOutgoingLink } from './noteOutgoingLinks';
import type { RailPeekRequest } from './railPeekRequest';
import { useNoteBacklinks } from './useNoteBacklinks';

interface Props {
  noteId: string;
  /** Null while the body must not be read (a PIN-locked note). */
  bodyMarkdown: string | null;
  /** The editor's deferred-load queue: `null` waits for it, omitted fetches at once. */
  secondaryLoadQueue?: SecondaryLoadQueue | null;
  onPeek: (request: RailPeekRequest) => void;
}

const UNKNOWN_MENTION_TITLE = 'Linked note';
export const LINKED_NOTE_MISSING_NOTICE = 'The note this links to no longer exists.';

/** A written id may predate a rename or a merge, so it is resolved (as a link click is) before
 * the peek reads it. */
function peekLinkedNote(link: NoteOutgoingLink, title: string, onPeek: Props['onPeek']) {
  api.resolveNoteLink(link.noteRef)
    .then((resolvedNoteId) => {
      if (resolvedNoteId) onPeek({ noteId: resolvedNoteId, title });
      else showToast({ kind: 'info', message: LINKED_NOTE_MISSING_NOTICE });
    })
    .catch((error) => {
      const described = describeError(error);
      showToast({ kind: 'error', message: `Could not open the linked note: ${described.summary}`, detail: described.detail });
    });
}

function LinkedFromList({ noteId, secondaryLoadQueue, onPeek }: Omit<Props, 'bodyMarkdown'>) {
  const backlinksLoad = useNoteBacklinks(noteId, secondaryLoadQueue);
  if (backlinksLoad.status === 'loading') return <p className="editor-rail-empty" role="status">Finding notes that link here…</p>;
  if (backlinksLoad.status === 'failed') {
    return <DescribedErrorMessage error={backlinksLoad.error} prefix="Could not list the notes that link here: " />;
  }
  if (backlinksLoad.backlinks.length === 0) return <p className="editor-rail-empty">No notes link here yet.</p>;
  return (
    <ul className="editor-rail-list">
      {backlinksLoad.backlinks.map((backlink) => (
        <li key={backlink.note_id}>
          <button
            type="button"
            className="editor-rail-row"
            aria-label={`Peek ${backlink.title}`}
            onClick={() => onPeek({ noteId: backlink.note_id, title: backlink.title })}
          >
            <span className="editor-rail-row-title">{backlink.title}</span>
            {backlink.excerpt && <span className="editor-rail-row-meta">{backlink.excerpt}</span>}
          </button>
        </li>
      ))}
    </ul>
  );
}

function LinksToList({ outgoingLinks, onPeek }: { outgoingLinks: NoteOutgoingLink[]; onPeek: Props['onPeek'] }) {
  const { noteTitles, requestNoteTitles } = useLazyNoteTitles();
  const hasLegacyMention = outgoingLinks.some((link) => link.linkText === null);
  useEffect(() => {
    if (hasLegacyMention) requestNoteTitles();
  }, [hasLegacyMention, requestNoteTitles]);
  const titleByUlid = useMemo(() => new Map(noteTitles.map((entry) => [
    noteReferenceUlid(entry.id), displayTitle(entry.title, entry.summary, entry.body_first_line),
  ])), [noteTitles]);

  if (outgoingLinks.length === 0) return <p className="editor-rail-empty">This note links to no other notes.</p>;
  return (
    <ul className="editor-rail-list">
      {outgoingLinks.map((link) => {
        const title = link.linkText ?? titleByUlid.get(link.targetUlid) ?? UNKNOWN_MENTION_TITLE;
        return (
          <li key={link.targetUlid}>
            <button
              type="button"
              className="editor-rail-row"
              aria-label={`Peek ${title}`}
              onClick={() => peekLinkedNote(link, title, onPeek)}
            >
              <span className="editor-rail-row-title">{title}</span>
              {link.headingSlug && <span className="editor-rail-row-meta">#{link.headingSlug}</span>}
            </button>
          </li>
        );
      })}
    </ul>
  );
}

export function EditorRailLinks({ noteId, bodyMarkdown, secondaryLoadQueue, onPeek }: Props) {
  const outgoingLinks = useMemo(() => (bodyMarkdown === null ? [] : noteOutgoingLinks(bodyMarkdown)), [bodyMarkdown]);
  return (
    <EditorRailSection sectionId="links">
      <h3 className="editor-rail-subheading">Linked from</h3>
      <LinkedFromList noteId={noteId} secondaryLoadQueue={secondaryLoadQueue} onPeek={onPeek} />
      <h3 className="editor-rail-subheading">Links to</h3>
      {bodyMarkdown === null
        ? <p className="editor-rail-empty">{LOCKED_NOTE_RAIL_NOTICE}</p>
        : <LinksToList outgoingLinks={outgoingLinks} onPeek={onPeek} />}
    </EditorRailSection>
  );
}
