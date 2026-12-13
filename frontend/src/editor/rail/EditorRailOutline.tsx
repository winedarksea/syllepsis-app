// The rail's Outline: the note's headings, each a button that scrolls the note to it. The heading
// is found on screen by its slug (findRenderedHeadingBySlug), the same lookup a heading link uses,
// so the outline and links agree about which heading is which.

import { useMemo, type CSSProperties, type RefObject } from 'react';
import { showToast } from '../../lib/toastStore';
import type { NoteDto, NoteScreenMode } from '../../types';
import { noteShowsHeadings } from '../useNoteHeadingJump';
import { EDITOR_RAIL_CONFIG, LOCKED_NOTE_RAIL_NOTICE } from './editorRailConfig';
import { EditorRailSection } from './EditorRailSection';
import { noteOutlineHeadings, type NoteOutlineHeading } from './noteOutline';
import {
  OUTLINE_HEADING_NOT_ON_SCREEN_NOTICE, OUTLINE_HEADING_READ_MODE_ONLY_NOTICE, scrollNoteBodyToHeading,
} from './scrollNoteBodyToHeading';

interface Props {
  note: NoteDto;
  mode: NoteScreenMode;
  /** Null while the body must not be read (a PIN-locked note). */
  bodyMarkdown: string | null;
  editorContainerRef: RefObject<HTMLElement | null>;
}

export function EditorRailOutline({ note, mode, bodyMarkdown, editorContainerRef }: Props) {
  const headings = useMemo(() => (bodyMarkdown === null ? [] : noteOutlineHeadings(bodyMarkdown)), [bodyMarkdown]);
  const minimumLevel = headings.reduce((lowest, heading) => Math.min(lowest, heading.level), Infinity);
  const jumpable = noteShowsHeadings(note, mode);

  const jumpTo = (heading: NoteOutlineHeading) => {
    const container = editorContainerRef.current;
    if (!container) return;
    const outcome = scrollNoteBodyToHeading(container, heading, mode);
    if (outcome === 'not-on-screen') showToast({ kind: 'info', message: OUTLINE_HEADING_NOT_ON_SCREEN_NOTICE });
    if (outcome === 'read-mode-only') showToast({ kind: 'info', message: OUTLINE_HEADING_READ_MODE_ONLY_NOTICE });
  };

  return (
    <EditorRailSection sectionId="outline" count={bodyMarkdown === null ? undefined : headings.length}>
      {bodyMarkdown === null ? (
        <p className="editor-rail-empty">{LOCKED_NOTE_RAIL_NOTICE}</p>
      ) : headings.length === 0 ? (
        <p className="editor-rail-empty">No headings. Start a line with # to add one.</p>
      ) : (
        <>
          {!jumpable && <p className="editor-rail-hint">Switch to Read or Edit to jump to a heading.</p>}
          <ol className="editor-rail-outline">
            {headings.map((heading) => {
              const indentLevel = Math.min(heading.level - minimumLevel, EDITOR_RAIL_CONFIG.maximumOutlineIndentLevel);
              return (
                <li key={heading.slug} className="editor-rail-outline-item" style={{ '--editor-rail-outline-indent': indentLevel } as CSSProperties}>
                  <button
                    type="button"
                    className="editor-rail-row"
                    disabled={!jumpable}
                    onClick={() => jumpTo(heading)}
                  >
                    {heading.text || 'Untitled heading'}
                  </button>
                </li>
              );
            })}
          </ol>
        </>
      )}
    </EditorRailSection>
  );
}
