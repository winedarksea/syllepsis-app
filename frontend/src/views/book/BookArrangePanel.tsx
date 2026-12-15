// Book View ▸ Arrange: every chapter with its note titles, each with Move up / Move down / Move….
// Up and Down first show where the note will sit (the neighbour preview under its row) and write on
// "Move here"; an Undo toast puts it back. Drag is deferred (keyboard and phone users need these
// buttons anyway). Each chapter links to the notes tagged with it that still wait for a place.

import type { CSSProperties } from 'react';
import { Icon } from '../../components/Icon';
import { PlacementPreviewStrip } from '../../placement/PlacementPreviewStrip';
import type { NeighbourProseLookup } from '../../placement/neighbourProse';
import type { RenderItem } from '../../types';
import { unplacedNotesLinkLabel, type ArrangeDirection, type ArrangeNote, type ArrangeSection } from './bookArrangeModel';
import { openNoteboxToPlaceForCategory } from '../notebox/noteboxCategoryFocus';
import { useBookArrangeMoves, type PendingArrangeMove } from './useBookArrangeMoves';
import { useUnplacedNoteCountsByCategory } from './useUnplacedNoteCountsByCategory';
// The neighbour preview strip is styled with the Place dialog's sheet.
import '../../placement/PlaceInBookDialog.css';
import './BookArrange.css';

const MOVE_ICON_SIZE = 18;
const LEADING_SECTION_LABEL = 'Before the first chapter';

interface BookArrangePanelProps {
  items: readonly RenderItem[];
  /** Book View's reload (it outlives this panel, for Undo after Done); resolves with the new items,
   *  or null if the read failed or Book View has closed. */
  reloadBookView: () => Promise<RenderItem[] | null>;
}

export function BookArrangePanel({ items, reloadBookView }: BookArrangePanelProps) {
  const moves = useBookArrangeMoves(items, reloadBookView);
  const unplacedCounts = useUnplacedNoteCountsByCategory(items);
  return (
    <section className="bv-arrange list-row-column" aria-label="Arrange">
      <p className="bv-arrange__intro">
        Move a note up or down within its chapter, or use Move… to place it anywhere in the book.
      </p>
      {moves.sections.map((section) => (
        <ArrangeSectionBlock
          key={section.key}
          section={section}
          unplacedCount={section.category ? unplacedCounts.get(section.category) ?? 0 : 0}
          pendingMove={moves.pendingMove}
          neighbourProse={moves.neighbourProse}
          committing={moves.committing}
          onRequestMove={(noteId, direction) => { void moves.requestMove(noteId, direction); }}
          onConfirmMove={() => { void moves.confirmMove(); }}
          onCancelMove={moves.cancelMove}
          onMoveWithDialog={(noteId) => { void moves.moveWithDialog(noteId); }}
        />
      ))}
    </section>
  );
}

interface ArrangeSectionBlockProps {
  section: ArrangeSection;
  unplacedCount: number;
  pendingMove: PendingArrangeMove | null;
  neighbourProse: NeighbourProseLookup;
  committing: boolean;
  onRequestMove: (noteId: string, direction: ArrangeDirection) => void;
  onConfirmMove: () => void;
  onCancelMove: () => void;
  onMoveWithDialog: (noteId: string) => void;
}

function ArrangeSectionBlock({ section, unplacedCount, pendingMove, ...rowHandlers }: ArrangeSectionBlockProps) {
  const headingId = `${section.key}-heading`;
  return (
    <section
      className="bv-arrange__section"
      aria-labelledby={headingId}
      style={{ '--toc-depth': section.depth } as CSSProperties}
    >
      <div className="bv-arrange__section-head">
        <h3 id={headingId} className="bv-arrange__section-title">{section.headingText ?? LEADING_SECTION_LABEL}</h3>
        {section.category && unplacedCount > 0 && (
          <button
            type="button"
            className="btn btn--ghost btn--sm bv-arrange__unplaced"
            onClick={() => openNoteboxToPlaceForCategory(section.category!)}
          >
            {unplacedNotesLinkLabel(unplacedCount, section.category)}
          </button>
        )}
      </div>
      {section.notes.length === 0
        ? <p className="bv-arrange__empty">No notes in this chapter.</p>
        : (
          <ol className="bv-arrange__notes">
            {section.notes.map((note, index) => (
              <ArrangeNoteRow
                key={note.id}
                note={note}
                isFirst={index === 0}
                isLast={index === section.notes.length - 1}
                pendingMove={pendingMove?.noteId === note.id ? pendingMove : null}
                {...rowHandlers}
              />
            ))}
          </ol>
        )}
    </section>
  );
}

interface ArrangeNoteRowProps extends Omit<ArrangeSectionBlockProps, 'section' | 'unplacedCount' | 'pendingMove'> {
  note: ArrangeNote;
  isFirst: boolean;
  isLast: boolean;
  pendingMove: PendingArrangeMove | null;
}

function ArrangeNoteRow({
  note, isFirst, isLast, pendingMove, neighbourProse, committing, onRequestMove, onConfirmMove, onCancelMove, onMoveWithDialog,
}: ArrangeNoteRowProps) {
  return (
    <li className="list-row bv-arrange-row" data-note-id={note.id}>
      <div className="bv-arrange-row__main">
        <span className="list-row__title bv-arrange-row__title">{note.title}</span>
        <div className="bv-arrange-row__actions">
          <button
            type="button"
            className="btn btn--ghost btn--sm btn--icon"
            aria-label={`Move up: ${note.title}`}
            title="Move up"
            disabled={isFirst || committing}
            onClick={() => onRequestMove(note.id, 'up')}
          >
            <Icon name="arrow_upward" size={MOVE_ICON_SIZE} />
          </button>
          <button
            type="button"
            className="btn btn--ghost btn--sm btn--icon"
            aria-label={`Move down: ${note.title}`}
            title="Move down"
            disabled={isLast || committing}
            onClick={() => onRequestMove(note.id, 'down')}
          >
            <Icon name="arrow_downward" size={MOVE_ICON_SIZE} />
          </button>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            aria-label={`Move…: ${note.title}`}
            disabled={committing}
            onClick={() => onMoveWithDialog(note.id)}
          >
            Move…
          </button>
        </div>
      </div>
      {pendingMove && (
        <ArrangeMovePreview
          pendingMove={pendingMove}
          noteTitle={note.title}
          neighbourProse={neighbourProse}
          committing={committing}
          onConfirm={onConfirmMove}
          onCancel={onCancelMove}
        />
      )}
    </li>
  );
}

function ArrangeMovePreview({ pendingMove, noteTitle, neighbourProse, committing, onConfirm, onCancel }: {
  pendingMove: PendingArrangeMove;
  noteTitle: string;
  neighbourProse: NeighbourProseLookup;
  committing: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const previewState = pendingMove.status === 'checking'
    ? { status: 'loading' as const }
    : pendingMove.status === 'refused'
      ? { status: 'failed' as const, message: pendingMove.reason }
      : { status: 'ready' as const, preview: pendingMove.preview };
  return (
    <div className="bv-arrange-preview">
      <PlacementPreviewStrip
        previewState={previewState}
        noteTitle={noteTitle}
        neighbourProse={neighbourProse}
        noteProse={neighbourProse(pendingMove.noteId, 'first-sentence')}
      />
      <div className="bv-arrange-preview__actions">
        <button type="button" className="btn btn--sm" onClick={onCancel} disabled={committing}>Cancel</button>
        {pendingMove.status === 'ready' && (
          <button type="button" className="btn btn--primary btn--sm" onClick={onConfirm} disabled={committing} autoFocus>
            {committing ? 'Moving…' : 'Move here'}
          </button>
        )}
      </div>
    </div>
  );
}
