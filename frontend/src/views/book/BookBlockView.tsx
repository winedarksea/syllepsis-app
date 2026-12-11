// Draws one windowed Book View block: a chapter heading, or a paragraph of one or more notes.
// Memoised because the windowing parent re-renders on every scroll frame.

import { memo } from 'react';
import { MarkdownRenderer } from '../../components/MarkdownRenderer';
import { Icon } from '../../components/Icon';
import { detectAccidentalWholeNoteCodeFence } from '../../lib/wholeNoteFence';
import type { NoteScreenMode } from '../../types';
import type { BookBlock, BookHeadingItem, BookNoteItem } from './bookBlocks';

const LIST_INDENT_PX_PER_LEVEL = 24;

type OpenNote = (id: string, mode?: NoteScreenMode) => void;

function HeadingTag({ heading, id, onOpenCategory }: {
  heading: BookHeadingItem;
  id: string;
  onOpenCategory: (category: string) => void;
}) {
  const level = Math.min(Math.max(heading.level, 1), 6);
  const opensCategory = heading.category !== '';
  const className = `bv-heading bv-h${level}${opensCategory ? ' bv-heading-link' : ''}`;
  const open = () => onOpenCategory(heading.category);
  const inner = opensCategory
    ? <span className="bv-heading-text" onClick={open} role="button" tabIndex={0} onKeyDown={(e) => e.key === 'Enter' && open()}>{heading.text}</span>
    : heading.text;
  const Tag = `h${level}` as 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6';
  return <Tag id={id} className={className}>{inner}</Tag>;
}

function BookNoteView({ note, onOpenNote }: { note: BookNoteItem; onOpenNote: OpenNote }) {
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
      onClick={() => onOpenNote(note.id)}
      role="button"
      tabIndex={0}
      onKeyDown={(e) => e.key === 'Enter' && onOpenNote(note.id)}
    >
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

export const BookBlockView = memo(function BookBlockView({ block, onOpenNote, onOpenCategory }: {
  block: BookBlock;
  onOpenNote: OpenNote;
  onOpenCategory: (category: string) => void;
}) {
  if (block.kind === 'heading') {
    return <HeadingTag heading={block.heading} id={block.headingId} onOpenCategory={onOpenCategory} />;
  }
  return <>{block.notes.map((note) => <BookNoteView key={note.id} note={note} onOpenNote={onOpenNote} />)}</>;
});
