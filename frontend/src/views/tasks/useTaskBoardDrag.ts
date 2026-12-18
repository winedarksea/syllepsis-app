// Moving a card between board columns: native drag-and-drop for mouse, and a pointer drag from
// the card's handle for touch (mobile WebViews do not fire native drag events). Either way the
// drop asks `onDropOnColumn`, which decides whether the status changes.

import { useRef, useState } from 'react';
import type { DragEvent, PointerEvent } from 'react';
import { TASK_BOARD_COLUMNS, type TaskBoardColumnId } from './taskModel';

/** Below this the pointer is still a tap on the handle, not a drag. Not raised for Done and
 * Cancelled cards: a drag starts only on the handle (phones have none) and moves a card only when
 * it ends over another column, and a reopening it causes offers Undo (taskReopeningUndo). */
const POINTER_DRAG_START_DISTANCE_PX = 6;
export const TASK_DROP_COLUMN_ATTRIBUTE = 'data-task-drop-column';

export interface PointerDragPreview {
  taskId: string;
  title: string;
  pointerId: number;
  startX: number;
  startY: number;
  currentX: number;
  currentY: number;
  dragging: boolean;
  targetColumn: TaskBoardColumnId | null;
}

export interface TaskCardDragHandlers {
  onPointerDown: (event: PointerEvent<HTMLElement>) => void;
  onPointerMove: (event: PointerEvent<HTMLElement>) => void;
  onPointerUp: (event: PointerEvent<HTMLElement>) => void;
  onPointerCancel: (event: PointerEvent<HTMLElement>) => void;
  onDragStart: (event: DragEvent<HTMLElement>) => void;
}

function columnUnderPointer(clientX: number, clientY: number): TaskBoardColumnId | null {
  const elementUnderPointer = document.elementFromPoint(clientX, clientY);
  const dropColumn = elementUnderPointer?.closest<HTMLElement>(`[${TASK_DROP_COLUMN_ATTRIBUTE}]`);
  const columnId = dropColumn?.getAttribute(TASK_DROP_COLUMN_ATTRIBUTE);
  return TASK_BOARD_COLUMNS.some((column) => column.id === columnId) ? columnId as TaskBoardColumnId : null;
}

function releasePointer(event: PointerEvent<HTMLElement>) {
  if (event.currentTarget.hasPointerCapture?.(event.pointerId)) {
    event.currentTarget.releasePointerCapture(event.pointerId);
  }
}

export function useTaskBoardDrag(onDropOnColumn: (taskId: string, column: TaskBoardColumnId) => void) {
  const [dragOverColumn, setDragOverColumn] = useState<TaskBoardColumnId | null>(null);
  const [pointerDragPreview, setPointerDragPreview] = useState<PointerDragPreview | null>(null);
  const pointerDragRef = useRef<PointerDragPreview | null>(null);

  const updatePointerDrag = (next: PointerDragPreview | null) => {
    pointerDragRef.current = next;
    setPointerDragPreview(next);
  };

  const handlersForCard = (taskId: string, title: string): TaskCardDragHandlers => ({
    onPointerDown: (event) => {
      if (event.pointerType === 'mouse' && event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      event.currentTarget.setPointerCapture?.(event.pointerId);
      updatePointerDrag({
        taskId, title, pointerId: event.pointerId,
        startX: event.clientX, startY: event.clientY, currentX: event.clientX, currentY: event.clientY,
        dragging: false, targetColumn: null,
      });
    },
    onPointerMove: (event) => {
      const current = pointerDragRef.current;
      if (!current || current.pointerId !== event.pointerId) return;
      event.preventDefault();
      const distance = Math.hypot(event.clientX - current.startX, event.clientY - current.startY);
      const dragging = current.dragging || distance >= POINTER_DRAG_START_DISTANCE_PX;
      const targetColumn = dragging ? columnUnderPointer(event.clientX, event.clientY) : null;
      updatePointerDrag({ ...current, currentX: event.clientX, currentY: event.clientY, dragging, targetColumn });
      setDragOverColumn(targetColumn);
    },
    onPointerUp: (event) => {
      const current = pointerDragRef.current;
      if (!current || current.pointerId !== event.pointerId) return;
      event.preventDefault();
      releasePointer(event);
      updatePointerDrag(null);
      setDragOverColumn(null);
      if (current.dragging && current.targetColumn) onDropOnColumn(current.taskId, current.targetColumn);
    },
    onPointerCancel: (event) => {
      const current = pointerDragRef.current;
      if (!current || current.pointerId !== event.pointerId) return;
      releasePointer(event);
      updatePointerDrag(null);
      setDragOverColumn(null);
    },
    onDragStart: (event) => {
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', taskId);
    },
  });

  const columnDropHandlers = (column: TaskBoardColumnId) => ({
    [TASK_DROP_COLUMN_ATTRIBUTE]: column,
    onDragOver: (event: DragEvent<HTMLElement>) => {
      event.preventDefault();
      setDragOverColumn(column);
    },
    onDragLeave: () => setDragOverColumn(null),
    onDrop: (event: DragEvent<HTMLElement>) => {
      event.preventDefault();
      setDragOverColumn(null);
      const taskId = event.dataTransfer.getData('text/plain');
      if (taskId) onDropOnColumn(taskId, column);
    },
  });

  return { dragOverColumn, pointerDragPreview, handlersForCard, columnDropHandlers };
}
