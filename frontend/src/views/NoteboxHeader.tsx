import { useCallback, useId, useState } from 'react';
import { Icon } from '../components/Icon';
import { SidebarMenuButton } from '../components/PageHeader';
import { NoteboxOptionsDialog, type NoteboxOptionsProps } from './NoteboxOptionsDialog';
import { NOTEBOX_SCOPES, type NoteboxScope } from './noteboxOptions';
import './NoteboxHeader.css';

interface NoteboxHeaderProps extends NoteboxOptionsProps {
  scope: NoteboxScope;
  onScopeChange: (scope: NoteboxScope) => void;
}

export function NoteboxHeader({ scope, onScopeChange, ...options }: NoteboxHeaderProps) {
  const [optionsOpen, setOptionsOpen] = useState(false);
  const optionsId = useId();
  const closeOptions = useCallback(() => setOptionsOpen(false), []);
  const activeFilterCount = Number(options.classification !== 'all')
    + Number(options.includeArchived)
    + Number(options.includePrivate);
  const optionsLabel = activeFilterCount === 0
    ? 'Filter and sort'
    : `Filter and sort, ${activeFilterCount} active ${activeFilterCount === 1 ? 'filter' : 'filters'}`;

  return (
    <header className="notebox-header">
      <SidebarMenuButton />
      <div className="notebox-heading">
        <h2>Notebox</h2>
        <div className="notebox-scope">
          <select
            aria-label="Note scope"
            value={scope}
            onChange={(event) => onScopeChange(event.target.value as NoteboxScope)}
          >
            {Object.entries(NOTEBOX_SCOPES).map(([value, label]) => (
              <option key={value} value={value}>{label}</option>
            ))}
          </select>
          <Icon name="expand_more" size={16} />
        </div>
      </div>
      <button
        type="button"
        className="btn btn--ghost btn--icon notebox-options-trigger"
        aria-label={optionsLabel}
        title={optionsLabel}
        aria-haspopup="dialog"
        aria-expanded={optionsOpen}
        aria-controls={optionsOpen ? optionsId : undefined}
        onClick={(event) => {
          event.currentTarget.focus({ preventScroll: true });
          setOptionsOpen(true);
        }}
      >
        <Icon name="tune" size={22} />
        {activeFilterCount > 0 && <span className="notebox-filter-count" aria-hidden="true">{activeFilterCount}</span>}
      </button>
      {optionsOpen && (
        <NoteboxOptionsDialog {...options} id={optionsId} onDismiss={closeOptions} />
      )}
    </header>
  );
}
