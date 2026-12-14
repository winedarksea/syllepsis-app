import type { RefObject } from 'react';
import { Icon } from '../components/Icon';
import type { WorldPinListEntry } from './worldPinListEntries';

/** The second route to every pin: a dot can be hard to hit, and coincident pins can only be
 * told apart by title. Also the keyboard and screen-reader path to the map's contents. */
export function WorldPinList({ headingRef, entries, filtered, onShowAllPins, onOpenNote, onOpenCategory }: {
  /** Focus target after a keyboard user opens a pin group. */
  headingRef?: RefObject<HTMLHeadingElement | null>;
  entries: WorldPinListEntry[];
  filtered: boolean;
  onShowAllPins: () => void;
  onOpenNote: (id: string) => void;
  onOpenCategory: (name: string) => void;
}) {
  return (
    <section className="wv-pin-list" aria-labelledby="wv-pin-list-heading">
      <div className="wv-pin-list-heading">
        <h3 id="wv-pin-list-heading" ref={headingRef} tabIndex={-1} aria-live="polite">
          {filtered ? 'Pins here' : 'Pins'} <span className="wv-pin-list-count">{entries.length}</span>
        </h3>
        {filtered && (
          <button type="button" className="btn btn--ghost btn--sm wv-text-action" onClick={onShowAllPins}>
            All pins
          </button>
        )}
      </div>
      {entries.length === 0 ? (
        <p className="wv-pin-list-empty">
          No pins on this world yet. Tap the map to copy a location token for a note.
        </p>
      ) : (
        <ul>
          {entries.map((entry) => (
            <li key={entry.key}>
              <button
                type="button"
                className="wv-pin-row"
                onClick={() => (entry.target.kind === 'note'
                  ? onOpenNote(entry.target.id)
                  : onOpenCategory(entry.target.name))}
              >
                <Icon name={entry.target.kind === 'note' ? 'description' : 'tag'} size={19} />
                <span className="wv-pin-row-label">{entry.label}</span>
                <Icon name="chevron_right" size={18} className="wv-pin-row-chevron" />
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
