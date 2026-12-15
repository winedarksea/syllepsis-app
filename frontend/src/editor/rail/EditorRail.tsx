// The editor's right rail at wide widths: Outline, Related (with the reason each is listed), Links
// (linked from / links to) and Commentary docked beside the note instead of over it. Every row
// that names another note opens a peek, so a glance never loses the writer's place; the peek's
// Open goes through the reading trail, so Back returns here.
//
// Narrow editors (phones, small windows, Focus mode) keep the old layout: the related strip under
// the note (rendered by the editor) and commentary as an overlay panel, rendered here.

import { useEffect, useRef, useState, type RefObject } from 'react';
import { NotePeek } from '../../components/NotePeek';
import type { OverflowMenuEntry } from '../../components/OverflowMenu';
import type { NoteDto, NoteScreenMode } from '../../types';
import { CommentaryPanel } from '../CommentaryPanel';
import type { OutlineHeadingRequest } from '../outlineHeadingSplitPoint';
import type { SecondaryLoadQueue } from '../useDeferredNoteSecondaryLoads';
import type { CommentaryFactCheckProps } from './CommentaryEmptyState';
import { EDITOR_RAIL_SECTION_LABELS } from './editorRailConfig';
import { EditorRailLinks } from './EditorRailLinks';
import { EditorRailOutline } from './EditorRailOutline';
import { EditorRailRelated } from './EditorRailRelated';
import type { RailPeekRequest } from './railPeekRequest';
import './EditorRail.css';

export interface EditorRailCommentary extends CommentaryFactCheckProps {
  open: boolean;
  count: number;
  focusId: string | null;
  onOpen: () => void;
  onClose: () => void;
  onApplied: (note: NoteDto) => void;
  prepareForApply: () => Promise<string | null>;
  onCountChange: (count: number) => void;
  unlockDelayHours: number;
  /** See CommentaryPanel. */
  textForFactCheck: string | null;
}

interface Props {
  /** True when the editor is wide enough for the rail (and not in Focus mode). */
  docked: boolean;
  note: NoteDto;
  mode: NoteScreenMode;
  /** The body as the reader sees it now; null while it must not be read (a PIN-locked note). */
  bodyMarkdown: string | null;
  /** The body commentary proposals are compared against (the unsaved text included). */
  currentBody: string;
  editorContainerRef: RefObject<HTMLElement | null>;
  /** See EditorRailOutline. */
  headingMenuItems: (heading: OutlineHeadingRequest) => OverflowMenuEntry[];
  /** The editor's deferred-load queue: `null` waits for it, omitted fetches at once. */
  secondaryLoadQueue?: SecondaryLoadQueue | null;
  commentary: EditorRailCommentary;
}

export function EditorRail({ docked, note, mode, bodyMarkdown, currentBody, editorContainerRef, headingMenuItems, secondaryLoadQueue, commentary }: Props) {
  const [peekedNote, setPeekedNote] = useState<RailPeekRequest | null>(null);
  const commentarySlotRef = useRef<HTMLDivElement>(null);

  // Opened from the header (or a job result) while the rail is long: bring Commentary into view.
  useEffect(() => {
    if (docked && commentary.open) commentarySlotRef.current?.scrollIntoView({ block: 'nearest' });
  }, [commentary.open, docked]);

  const commentaryPanel = commentary.open && (
    <CommentaryPanel
      note={note}
      docked={docked}
      currentBody={currentBody}
      focusId={commentary.focusId}
      onClose={commentary.onClose}
      onApplied={commentary.onApplied}
      prepareForApply={commentary.prepareForApply}
      onCountChange={commentary.onCountChange}
      unlockDelayHours={commentary.unlockDelayHours}
      textForFactCheck={commentary.textForFactCheck}
      saveEditorTextFirst={commentary.saveEditorTextFirst}
      factCheckDisabledReason={commentary.factCheckDisabledReason}
    />
  );
  // Rendered whatever the width: the writer opened this peek, so a resize or Focus mode that
  // undocks the rail must not hide it unclosed (it would then reappear on its own when re-docked).
  const notePeek = peekedNote && (
    <NotePeek noteId={peekedNote.noteId} fallbackTitle={peekedNote.title} onClose={() => setPeekedNote(null)} />
  );
  if (!docked) return (commentaryPanel || notePeek) ? <>{commentaryPanel}{notePeek}</> : null;

  return (
    <aside className="editor-rail" aria-label="Note outline and connections">
      <EditorRailOutline
        note={note} mode={mode} bodyMarkdown={bodyMarkdown} editorContainerRef={editorContainerRef} headingMenuItems={headingMenuItems}
      />
      <EditorRailRelated
        noteId={note.id}
        noteCategories={note.categories}
        secondaryLoadQueue={secondaryLoadQueue}
        onPeek={setPeekedNote}
      />
      <EditorRailLinks noteId={note.id} bodyMarkdown={bodyMarkdown} secondaryLoadQueue={secondaryLoadQueue} onPeek={setPeekedNote} />
      <div ref={commentarySlotRef} className="editor-rail-commentary">
        {commentaryPanel || (
          <button
            type="button"
            className="editor-rail-commentary-open btn btn--ghost btn--sm"
            onClick={commentary.onOpen}
            aria-label={commentary.count > 0 ? `Show commentary, ${commentary.count} items` : 'Show commentary'}
          >
            <span className="editor-rail-section-chevron" aria-hidden="true">▸</span>
            {EDITOR_RAIL_SECTION_LABELS.commentary}
            {commentary.count > 0 && <span className="editor-rail-section-count">{commentary.count}</span>}
          </button>
        )}
      </div>
      {notePeek}
    </aside>
  );
}
