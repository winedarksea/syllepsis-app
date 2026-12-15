import { useState } from 'react';
import { Icon } from '../../components/Icon';
import type { ImportDuplicateMatch } from '../../types';
import type { EditableImportItem } from './previewItemKeys';
import { DuplicateHint } from './DuplicateHint';
import { PREVIEW_POSITION_ATTRIBUTE } from './importSectionIndex';
import { PRIOR_KIND_LABELS } from '../../placement/placementDialogConfig';
import { sourcePageLabel } from '../../lib/noteSource';

const BLOCK_LABEL: Record<string, string> = {
  paragraph: 'Paragraph',
  list: 'List',
  table: 'Table',
  code: 'Code',
};


interface PreviewItemCardProps {
  item: EditableImportItem;
  displayNumber: number;
  /** Compact cards render read-only until expanded (a large import's grouped preview). */
  compact: boolean;
  /** Set where notes can be ticked for a shared action. */
  selection?: { selected: boolean; onToggle: () => void };
  /** Existing notes this item may repeat (informational; nothing is unticked automatically). */
  duplicateMatches: ImportDuplicateMatch[];
  /** Notes this import already saved, so a duplicate among them reads "In this import". */
  savedNoteIdsThisImport: ReadonlySet<string>;
  onChange: (patch: Partial<EditableImportItem>) => void;
  onRemove: () => void;
}

/**
 * One preview note card. The category add-input references the shared
 * `#ti-known-categories` datalist rendered once by the view.
 */
export function PreviewItemCard({
  item, displayNumber, compact, selection, duplicateMatches, savedNoteIdsThisImport, onChange, onRemove,
}: PreviewItemCardProps) {
  const [expanded, setExpanded] = useState(false);
  const [newCategory, setNewCategory] = useState('');
  const editable = !compact || expanded;

  const addCategory = () => {
    const slug = newCategory.trim().toLowerCase().replace(/^#/, '').replace(/\s+/g, '-');
    if (!slug) return;
    if (!item.categories.includes(slug) && item.category_context !== slug) {
      onChange({ categories: [...item.categories, slug] });
    }
    setNewCategory('');
  };

  return (
    <article
      // The section index scrolls to and focuses cards by position (displayNumber is 1-based).
      {...{ [PREVIEW_POSITION_ATTRIBUTE]: displayNumber - 1 }}
      tabIndex={-1}
      className={`ti-preview-item${item.accepted ? '' : ' ti-item-rejected'}`}
      style={item.depth > 0 ? { marginLeft: `${Math.min(item.depth, 4) * 20}px` } : undefined}
    >
      <div className="ti-preview-item-header">
        {selection && (
          <input
            type="checkbox"
            className="ti-item-select"
            aria-label={`Select note ${displayNumber}`}
            checked={selection.selected}
            onChange={selection.onToggle}
          />
        )}
        <span className="ti-item-index">{displayNumber}</span>
        <span className={`ti-kind ti-kind-${item.block_kind}`}>{BLOCK_LABEL[item.block_kind]}</span>
        {item.parent_index != null && (
          <span className="ti-chip ti-chip-split" title="Promoted out of a larger outline subtree">
            <Icon name="call_split" size={14} />
            <span>split from parent</span>
          </span>
        )}
        {item.intended_prior && (
          <span className="ti-prior" title="How this note joins the one before it in the book">
            {PRIOR_KIND_LABELS[item.intended_prior.kind]}
          </span>
        )}
        {sourcePageLabel(item) && <span className="ti-prior ti-item-pages" title="Pages this note's text came from">{sourcePageLabel(item)}</span>}
        <span className="ti-item-header-spacer" />
        <button
          className={`btn btn--icon ti-icon-btn ti-accept-btn${item.accepted ? ' ti-accept-btn-on' : ''}`}
          onClick={() => onChange({ accepted: !item.accepted })}
          title={item.accepted ? 'Excluded from import when toggled off' : 'Rejected — click to include again'}
        >
          <Icon name={item.accepted ? 'check_circle' : 'radio_button_unchecked'} size={17} />
        </button>
        {compact && (
          <button className="btn btn--icon ti-icon-btn" onClick={() => setExpanded((value) => !value)} title={expanded ? 'Collapse' : 'Edit'}>
            <Icon name={expanded ? 'unfold_less' : 'edit'} size={17} />
          </button>
        )}
        <button className="btn btn--icon ti-icon-btn" onClick={onRemove} title="Remove from import">
          <Icon name="close" size={17} />
        </button>
      </div>

      {editable ? (
        <>
          <input
            className="ti-title-input"
            value={item.title}
            onChange={(event) => onChange({ title: event.target.value })}
          />
          <textarea
            className="ti-body-input"
            value={item.body}
            onChange={(event) => onChange({ body: event.target.value })}
          />
        </>
      ) : (
        <div className="ti-compact-preview">
          <strong>{item.title || 'Untitled'}</strong>
          <span>{firstLine(item.body)}</span>
        </div>
      )}

      <div className="ti-category-editor">
        {item.category_context && (
          <span className="ti-chip ti-chip-primary" title="Section category from the split">
            #{item.category_context}
          </span>
        )}
        {item.categories.map((category) => (
          <span key={category} className="ti-chip">
            #{category}
            <button
              className="ti-chip-remove"
              onClick={() => onChange({ categories: item.categories.filter((c) => c !== category) })}
              title={`Remove #${category}`}
            >
              <Icon name="close" size={13} />
            </button>
          </span>
        ))}
        {editable && (
          <span className="ti-chip-add">
            <input
              list="ti-known-categories"
              value={newCategory}
              placeholder="+ category"
              onChange={(event) => setNewCategory(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter') {
                  event.preventDefault();
                  addCategory();
                }
              }}
              onBlur={addCategory}
            />
          </span>
        )}
      </div>

      <DuplicateHint
        matches={duplicateMatches}
        savedNoteIdsThisImport={savedNoteIdsThisImport}
        accepted={item.accepted}
        onUntick={() => onChange({ accepted: false })}
      />

      {item.warnings.map((warning) => (
        <div key={warning} className="ti-warning">{warning}</div>
      ))}
    </article>
  );
}

function firstLine(text: string): string {
  const line = text.split('\n', 1)[0] ?? '';
  return line.length > 140 ? `${line.slice(0, 140)}…` : line;
}
