// Shared empty state for list-style views (Notebox, Book View, Trash, Search): a calm centred
// block with a title, an optional muted description and at most one next-step action. Static
// content, so no live region; views that announce result changes do that themselves.
//
// API:
//   <EmptyState
//     title="Write your first note"
//     description="Notes you write land here until they have a place in the book."
//     action={{ label: 'New Note', icon: 'add', onClick: createNote }}
//   />
//   title           required; a <p> by default, or an <h2>/<h3> when headingLevel is given
//                   (only where the empty state is a real section of the page outline)
//   description     optional muted text under the title
//   action          optional single button; `primary` (default true) picks .btn--primary;
//                   `disabledReason` disables it and becomes its tooltip (why it cannot run here)
//   children        optional extra content under the action (e.g. a hint or link) for rare cases
//   className       layout-only modifier from the host view (e.g. flex sizing)

import type { ReactNode } from 'react';
import { Icon } from './Icon';
import './EmptyState.css';

export interface EmptyStateAction {
  label: string;
  onClick: () => void;
  /** Material Symbols ligature name, shown before the label. */
  icon?: string;
  /** Primary fill by default: an empty state's action is the one thing to do next. */
  primary?: boolean;
  /** True while the action runs, so a second click cannot start it twice. */
  busy?: boolean;
  /** Set where the action cannot run (e.g. a PIN-locked note): disables it and is its tooltip. */
  disabledReason?: string;
}

export type EmptyStateHeadingLevel = 2 | 3;

export interface EmptyStateProps {
  title: string;
  description?: ReactNode;
  action?: EmptyStateAction;
  headingLevel?: EmptyStateHeadingLevel;
  children?: ReactNode;
  className?: string;
}

const EMPTY_STATE_ACTION_ICON_SIZE_PX = 16;

function EmptyStateTitle({ title, headingLevel }: { title: string; headingLevel?: EmptyStateHeadingLevel }) {
  if (headingLevel === 2) return <h2 className="empty-state__title">{title}</h2>;
  if (headingLevel === 3) return <h3 className="empty-state__title">{title}</h3>;
  return <p className="empty-state__title">{title}</p>;
}

export function EmptyState({ title, description, action, headingLevel, children, className }: EmptyStateProps) {
  const isPrimaryAction = action?.primary ?? true;
  return (
    <div className={className ? `empty-state ${className}` : 'empty-state'}>
      <EmptyStateTitle title={title} headingLevel={headingLevel} />
      {description != null && <div className="empty-state__description">{description}</div>}
      {action && (
        <button
          type="button"
          className={isPrimaryAction ? 'btn btn--primary empty-state__action' : 'btn empty-state__action'}
          onClick={action.onClick}
          disabled={action.busy === true || action.disabledReason !== undefined}
          title={action.disabledReason}
        >
          {action.icon && <Icon name={action.icon} size={EMPTY_STATE_ACTION_ICON_SIZE_PX} />}
          {action.label}
        </button>
      )}
      {children}
    </div>
  );
}
