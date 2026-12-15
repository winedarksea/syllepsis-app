// Draws one windowed Book View block: a chapter heading, or a paragraph of one or more notes.
// Memoised because the windowing parent re-renders on every scroll frame.

import { memo } from 'react';
import { MarkdownRenderer } from '../../components/MarkdownRenderer';
import { Icon } from '../../components/Icon';
import { noteListTitle } from '../../lib/utils';
import { detectAccidentalWholeNoteCodeFence } from '../../lib/wholeNoteFence';
import type { NoteScreenMode } from '../../types';
import type { BookBlock, BookHeadingItem, BookNoteItem } from './bookBlocks';
import type { ProseClickGate } from './useProseClickGate';

const LIST_INDENT_PX_PER_LEVEL = 24;
const OPEN_NOTE_ICON_SIZE = 16;

type OpenNote = (id: string, mode?: NoteScreenMode) => void;
type OpenOnPlainClick = ProseClickGate['openOnPlainClick'];

function HeadingTag({ heading, id, onOpenCategory, openOnPlainClick }: {
  heading: BookHeadingItem;
  id: string;
  onOpenCategory: (category: string) => void;
  openOnPlainClick: OpenOnPlainClick;
}) {
  const level = Math.min(Math.max(heading.level, 1), 6);
  const opensCategory = heading.category !== '';
  const className = `bv-heading bv-h${level}${opensCategory ? ' bv-heading-link' : ''}`;
  const open = () => onOpenCategory(heading.category);
  const inner = opensCategory
    ? <span className="bv-heading-text" onClick={(e) => openOnPlainClick(e, open)} role="button" tabIndex={0} onKeyDown={(e) => e.key === 'Enter' && open()}>{heading.text}</span>
    : heading.text;
  const Tag = `h${level}` as 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6';
  return <Tag id={id} className={className}>{inner}</Tag>;
}

function BookNoteView({ note, onOpenNote, openOnPlainClick }: {
  note: BookNoteItem;
  onOpenNote: OpenNote;
  openOnPlainClick: OpenOnPlainClick;
}) {
  const isListItem = note.list_depth > 0;
  const indentLevels = isListItem ? note.list_depth - 1 : note.indented ? 1 : 0;
  const content = note.body || note.summary;
  const accidentalWholeNoteFence = detectAccidentalWholeNoteCodeFence(content);

  return (
    <div
      className={[
        'bv-note',
        isListItem ? 'bv-note-list' : '',
        note.indented ? 'bv-note-indented' : '',
        note.join === 'same_paragraph' ? 'bv-note-inline' : '',
      ].join(' ').trim()}
      style={indentLevels > 0 ? { marginLeft: `${indentLevels * LIST_INDENT_PX_PER_LEVEL}px` } : undefined}
      data-note-id={note.id}
      // An article, not a button: it holds links and buttons of its own.
      role="article"
      aria-label={noteListTitle(note)}
      aria-keyshortcuts="Enter"
      tabIndex={0}
      onClick={(event) => openOnPlainClick(event, () => onOpenNote(note.id))}
      // Enter on a link or button inside the note belongs to that control.
      onKeyDown={(event) => event.key === 'Enter' && event.target === event.currentTarget && onOpenNote(note.id)}
    >
      {/* Not a tab stop: the note itself is one, and focusing it shows this action. */}
      <button
        type="button"
        className="btn btn--ghost btn--sm btn--icon bv-open-note"
        aria-label={`Open note: ${noteListTitle(note)}`}
        title="Open note"
        tabIndex={-1}
        onClick={(event) => {
          event.stopPropagation();
          onOpenNote(note.id);
        }}
      >
        <Icon name="open_in_full" size={OPEN_NOTE_ICON_SIZE} />
      </button>
      {isListItem && <span className="bv-list-marker">{note.numbered ? '1.' : '•'}</span>}
      <div className="bv-note-body">
        {accidentalWholeNoteFence && (
          <div className="bv-repair-callout">
            <span>This note is stored as one fenced code block.</span>
            <button
              type="button"
              className="btn btn--sm"
              onClick={(event) => {
                event.stopPropagation();
                onOpenNote(note.id, 'source');
              }}
            >
              Open source to repair
            </button>
          </div>
        )}
        {note.pin_locked ? (
          <span className="bv-empty-body bv-locked-body">
            <Icon name="lock" size={12} /> Locked — enter PIN to view
          </span>
        ) : content.trim() ? (
          <MarkdownRenderer markdown={content} className="bv-rendered-note prose" />
        ) : (
          <span className="bv-empty-body">(empty)</span>
        )}
      </div>
    </div>
  );
}

export const BookBlockView = memo(function BookBlockView({ block, onOpenNote, onOpenCategory, openOnPlainClick }: {
  block: BookBlock;
  onOpenNote: OpenNote;
  onOpenCategory: (category: string) => void;
  openOnPlainClick: OpenOnPlainClick;
}) {
  if (block.kind === 'heading') {
    return (
      <HeadingTag
        heading={block.heading}
        id={block.headingId}
        onOpenCategory={onOpenCategory}
        openOnPlainClick={openOnPlainClick}
      />
    );
  }
  return (
    <>
      {block.notes.map((note) => (
        <BookNoteView key={note.id} note={note} onOpenNote={onOpenNote} openOnPlainClick={openOnPlainClick} />
      ))}
    </>
  );
});
