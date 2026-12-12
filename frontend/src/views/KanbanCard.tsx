// One note card on the Kanban board: drag handle, status badge and menu, metadata.

import type { KeyboardEvent, PointerEvent } from 'react';
import { Icon } from '../components/Icon';
import { formatListDate } from '../lib/formatDate';
import { humanize } from '../lib/utils';
import type { GraphAnalysisNode, NoteStatus } from '../types';
import { kanbanCardHeading, NOTE_STATUS_LABELS, NOTE_STATUS_OPTIONS } from './kanbanModel';
import { NOTEBOX_CLASSIFICATIONS } from './noteboxOptions';

const STATUS_ICONS: Record<NoteStatus | 'none', string> = {
  none: 'radio_button_unchecked',
  open: 'radio_button_unchecked',
  active: 'play_circle',
  needs_clarification: 'help',
  deferred: 'schedule',
  cancelled: 'block',
  done: 'task_alt',
};

export function KanbanCard({
  node,
  busy,
  menuOpen,
  colorClass,
  onOpen,
  onToggleMenu,
  onStatusChange,
  onPointerDragStart,
  onPointerDragMove,
  onPointerDragEnd,
  onPointerDragCancel,
}: {
  node: GraphAnalysisNode;
  busy: boolean;
  menuOpen: boolean;
  colorClass: string;
  onOpen: () => void;
  onToggleMenu: () => void;
  onStatusChange: (status: NoteStatus | null) => void;
  onPointerDragStart: (event: PointerEvent<HTMLElement>) => void;
  onPointerDragMove: (event: PointerEvent<HTMLElement>) => void;
  onPointerDragEnd: (event: PointerEvent<HTMLElement>) => void;
  onPointerDragCancel: (event: PointerEvent<HTMLElement>) => void;
}) {
  const statusKey = node.status ?? 'none';
  const { title, titleIsSummary } = kanbanCardHeading(node);
  return (
    <article
      className={`kb-card ${colorClass}${node.status === 'cancelled' ? ' kb-card--cancelled' : ''}`}
      role="button"
      tabIndex={0}
      aria-busy={busy}
      onClick={onOpen}
      onKeyDown={(event) => {
        if (event.key === 'Enter') onOpen();
      }}
    >
      <div className="kb-card-topline">
        <span
          className="kb-drag-handle"
          draggable
          role="button"
          tabIndex={0}
          title="Drag note"
          aria-label={`Drag ${title}`}
          onClick={(event) => event.stopPropagation()}
          onPointerDown={onPointerDragStart}
          onPointerMove={onPointerDragMove}
          onPointerUp={onPointerDragEnd}
          onPointerCancel={onPointerDragCancel}
          onDragStart={(event) => {
            event.dataTransfer.effectAllowed = 'move';
            event.dataTransfer.setData('text/plain', node.id);
          }}
        >
          <Icon name="drag_indicator" size={18} />
        </span>
        <span className="kb-status-badge">
          <Icon name={STATUS_ICONS[statusKey]} size={15} />
          {NOTE_STATUS_LABELS[statusKey]}
        </span>
        {node.starred && <Icon name="star" size={15} fill className="kb-star" title="Starred" />}
        <button
          type="button"
          className="btn btn--ghost btn--icon btn--sm kb-status-menu-button"
          aria-expanded={menuOpen}
          aria-label={`Change status for ${title}`}
          onClick={(event) => {
            event.stopPropagation();
            onToggleMenu();
          }}
          onKeyDown={stopKeyEventFromStatusControl}
        >
          <Icon name="more_horiz" size={18} />
        </button>
        {menuOpen && (
          <div
            className="kb-status-menu"
            onClick={(event) => event.stopPropagation()}
            onKeyDown={stopKeyEventFromStatusControl}
          >
            {NOTE_STATUS_OPTIONS.map((status) => {
              const key = status ?? 'none';
              return (
                <button
                  key={key}
                  type="button"
                  className={node.status === status ? 'active' : ''}
                  onClick={() => onStatusChange(status)}
                >
                  <Icon name={STATUS_ICONS[key]} size={15} />
                  {NOTE_STATUS_LABELS[key]}
                </button>
              );
            })}
          </div>
        )}
      </div>
      <h4 className="kb-card-title">{title}</h4>
      {node.summary && !titleIsSummary && <p className="kb-card-summary">{node.summary}</p>}
      <div className="kb-card-meta">
        <span>{NOTEBOX_CLASSIFICATIONS[node.classification]}</span>
        {node.type !== 'note' && <span>{node.type}</span>}
        <span>{humanize(node.priority)}</span>
      </div>
      {node.categories.length > 0 && (
        <div className="kb-card-tags">
          {node.categories.map((category) => <span key={category}>#{category}</span>)}
        </div>
      )}
      <time className="kb-card-date" dateTime={node.updated}>
        Updated {formatListDate(node.updated) ?? node.updated}
      </time>
    </article>
  );
}

// The card is a role=button that opens the note on Enter. Keys pressed on its status
// controls must not bubble to that handler, or changing a status also opens the note.
function stopKeyEventFromStatusControl(event: KeyboardEvent<HTMLElement>) {
  event.stopPropagation();
}