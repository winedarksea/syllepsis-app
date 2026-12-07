// Renders the sorted book as a continuous document (headings + paragraphs/bullets).
// Export buttons let users save the book as Markdown or HTML.

import { useCallback, useEffect, useState } from 'react';
import { save as saveDialog, open as openDialog } from '@tauri-apps/plugin-dialog';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { PageHeader } from '../components/PageHeader';
import { MarkdownRenderer } from '../components/MarkdownRenderer';
import { Icon } from '../components/Icon';
import { detectAccidentalWholeNoteCodeFence } from '../lib/wholeNoteFence';
import { usePlatformBooksFolder } from '../lib/platformBooksFolder';
import type { PublishReport, RenderItem } from '../types';
import './BookView.css';

// ── HeadingTag ───────────────────────────────────────────────────────────────

function HeadingTag({ level, text, id, onClick }: { level: number; text: string; id: string; onClick?: () => void }) {
  const l = Math.min(Math.max(level, 1), 6);
  const cls = `bv-heading bv-h${l}${onClick ? ' bv-heading-link' : ''}`;
  const inner = onClick
    ? <span className="bv-heading-text" onClick={onClick} role="button" tabIndex={0} onKeyDown={(e) => e.key === 'Enter' && onClick()}>{text}</span>
    : text;
  if (l === 1) return <h1 id={id} className={cls}>{inner}</h1>;
  if (l === 2) return <h2 id={id} className={cls}>{inner}</h2>;
  if (l === 3) return <h3 id={id} className={cls}>{inner}</h3>;
  if (l === 4) return <h4 id={id} className={cls}>{inner}</h4>;
  if (l === 5) return <h5 id={id} className={cls}>{inner}</h5>;
  return <h6 id={id} className={cls}>{inner}</h6>;
}

// ── headingId — stable DOM id for a heading ──────────────────────────────────

function headingId(category: string, index: number): string {
  return category
    ? `bv-h-${category.replace(/\s+/g, '-').toLowerCase()}`
    : `bv-h-${index}`;
}

// ── BookToc ───────────────────────────────────────────────────────────────────

interface TocEntry { id: string; level: number; text: string }

/** A sticky side column on wide shells. Narrow shells have no room for the column, so the same
 *  list opens as a panel from the header's Contents button (`narrowOpen`) and closes on a pick. */
function BookToc({ headings, narrowOpen, onNavigated }: {
  headings: TocEntry[];
  narrowOpen: boolean;
  onNavigated: () => void;
}) {
  const scrollTo = useCallback((id: string, e: React.MouseEvent) => {
    e.preventDefault();
    document.getElementById(id)?.scrollIntoView({ behavior: 'smooth' });
    onNavigated();
  }, [onNavigated]);

  return (
    <nav className={`bv-toc${narrowOpen ? ' bv-toc--narrow-open' : ''}`} aria-label="Table of contents">
      <div className="bv-toc-title">Contents</div>
      <ul>
        {headings.map((h) => (
          <li key={h.id} className={`bv-toc-item bv-toc-h${h.level}`}>
            <a href={`#${h.id}`} onClick={(e) => scrollTo(h.id, e)}>
              {h.text}
            </a>
          </li>
        ))}
      </ul>
    </nav>
  );
}

// ── BookView ─────────────────────────────────────────────────────────────────

export function BookView() {
  const { openEditor, book, setActiveCategory, setView } = useStore();
  const [items, setItems] = useState<RenderItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [publishReport, setPublishReport] = useState<PublishReport | null>(null);
  const [publishNotice, setPublishNotice] = useState<string | null>(null);
  const [narrowTocOpen, setNarrowTocOpen] = useState(false);
  const closeNarrowToc = useCallback(() => setNarrowTocOpen(false), []);
  // Publishing writes a site into a chosen folder; phones have no folder picker.
  const folderPickerAvailable = usePlatformBooksFolder() === null;

  useEffect(() => {
    api.bookView()
      .then(setItems)
      .catch((e) => setError(String(e)))
      .finally(() => setLoading(false));
  }, []);

  const exportMarkdown = useCallback(async () => {
    const path = await saveDialog({
      title: 'Export book as Markdown',
      defaultPath: `${book?.name ?? 'book'}.md`,
      filters: [{ name: 'Markdown', extensions: ['md'] }],
    });
    if (!path || typeof path !== 'string') return;
    setExporting(true);
    try {
      await api.exportMarkdownToFile(path);
    } catch (e) { alert(String(e)); }
    finally { setExporting(false); }
  }, [book]);

  const exportHtml = useCallback(async () => {
    const path = await saveDialog({
      title: 'Export book as HTML',
      defaultPath: `${book?.name ?? 'book'}.html`,
      filters: [{ name: 'HTML', extensions: ['html', 'htm'] }],
    });
    if (!path || typeof path !== 'string') return;
    setExporting(true);
    try {
      await api.exportHtml(path);
    } catch (e) { alert(String(e)); }
    finally { setExporting(false); }
  }, [book]);

  const publish = useCallback(async () => {
    const dir = await openDialog({ directory: true, multiple: false, title: 'Choose output folder for the published site' });
    if (!dir || typeof dir !== 'string') return;
    setExporting(true);
    setError(null);
    try {
      const report = await api.publishSite(dir);
      setPublishReport(report);
      setPublishNotice(
        `Published ${report.published_notes} note${report.published_notes !== 1 ? 's' : ''}` +
        `${report.excluded_private > 0 ? ` · ${report.excluded_private} withheld` : ''}` +
        `${report.missing_assets.length > 0 ? ` · ${report.missing_assets.length} missing asset${report.missing_assets.length !== 1 ? 's' : ''}` : ''}` +
        ` → ${report.index_path}`,
      );
    } catch (e) { setError(String(e)); }
    finally { setExporting(false); }
  }, []);

  if (loading) return <div className="bv-state">Loading book…</div>;
  if (error && items.length === 0) return <div className="bv-state bv-error">{error}</div>;
  if (items.length === 0) {
    return (
      <div className="bv-state bv-empty">
        <p>No sorted notes yet.</p>
        <p>Categorise notes in the Notebox to start building your book.</p>
      </div>
    );
  }

  const headings: TocEntry[] = items
    .filter((it): it is Extract<RenderItem, { kind: 'heading' }> => it.kind === 'heading')
    .map((it, i) => ({ id: headingId(it.category, i), level: it.level, text: it.text }));

  return (
    <div className="bv-root selectable">
      <PageHeader title={book?.name ?? 'Book'}>
        {headings.length > 0 && (
          <button
            className="bv-export-btn bv-toc-toggle"
            onClick={() => setNarrowTocOpen((open) => !open)}
            aria-expanded={narrowTocOpen}
          >
            Contents
          </button>
        )}
        <button className="bv-export-btn" onClick={exportMarkdown} disabled={exporting}>
          Export Markdown
        </button>
        <button className="bv-export-btn" onClick={exportHtml} disabled={exporting}>
          Export HTML
        </button>
        {folderPickerAvailable && (
          <button className="bv-export-btn" onClick={publish} disabled={exporting}>
            Publish…
          </button>
        )}
      </PageHeader>

      {error && <div className="bv-publish-error" onClick={() => setError(null)}>{error}</div>}

      {publishNotice && (
        <div className="bv-publish-notice">
          <span>{publishNotice}</span>
          {publishReport && publishReport.excluded_private > 0 && (
            <button className="bv-publish-link" onClick={() => setView('privacy')}>
              Why were notes withheld?
            </button>
          )}
          <button className="bv-publish-link" onClick={() => { setPublishNotice(null); setPublishReport(null); }}>
            Dismiss
          </button>
        </div>
      )}

      {publishReport && (
        <section className="bv-publish-report">
          <p className="bv-publish-report-line">
            {publishReport.pages_written.length} page{publishReport.pages_written.length !== 1 ? 's' : ''} written to {publishReport.index_path}.
          </p>
          {publishReport.withheld_notes.length > 0 && (
            <div className="bv-publish-withheld">
              <span className="bv-publish-withheld-label">Withheld ({publishReport.withheld_notes.length}):</span>
              {publishReport.withheld_notes.map((n) => (
                <button key={n.id} className="bv-publish-note" onClick={() => openEditor(n.id)}>{n.title || '(untitled)'}</button>
              ))}
            </div>
          )}
          {publishReport.stale_removed.length > 0 && (
            <p className="bv-publish-report-line">
              Removed {publishReport.stale_removed.length} stale file{publishReport.stale_removed.length !== 1 ? 's' : ''}: {publishReport.stale_removed.join(', ')}
            </p>
          )}
          {publishReport.missing_assets.length > 0 && (
            <p className="bv-publish-report-line bv-publish-missing-assets">
              {publishReport.missing_assets.length} referenced asset{publishReport.missing_assets.length !== 1 ? 's are' : ' is'} missing
              or unreadable and will not display on the site: {publishReport.missing_assets.join(', ')}
            </p>
          )}
        </section>
      )}

      <div className="bv-body">
        <div className="bv-document">
          {items.map((item, i) => {
            if (item.kind === 'heading') {
              return (
                <HeadingTag
                  key={i}
                  id={headingId(item.category, i)}
                  level={item.level}
                  text={item.text}
                  onClick={item.category ? () => { setActiveCategory(item.category); setView('category'); } : undefined}
                />
              );
            }

            const note = item;
            const isListItem = note.list_depth > 0;
            const indent = isListItem ? (note.list_depth - 1) * 24 : note.indented ? 24 : 0;
            const content = note.body || note.summary;
            const accidentalWholeNoteFence = detectAccidentalWholeNoteCodeFence(content);

            return (
              <div
                key={note.id}
                className={[
                  'bv-note',
                  isListItem ? 'bv-note-list' : '',
                  note.indented ? 'bv-note-indented' : '',
                  note.join === 'same_paragraph' ? 'bv-note-inline' : '',
                ].join(' ').trim()}
                style={indent > 0 ? { marginLeft: `${indent}px` } : undefined}
                onClick={() => openEditor(note.id)}
                role="button"
                tabIndex={0}
                onKeyDown={(e) => e.key === 'Enter' && openEditor(note.id)}
              >
                {isListItem && (
                  <span className="bv-list-marker">{note.numbered ? '1.' : '•'}</span>
                )}
                <div className="bv-note-body">
                  {accidentalWholeNoteFence && (
                    <div className="bv-repair-callout">
                      <span>This note is stored as one fenced code block.</span>
                      <button
                        type="button"
                        onClick={(event) => {
                          event.stopPropagation();
                          openEditor(note.id, 'source');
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
                    <MarkdownRenderer markdown={content} className="bv-rendered-note" />
                  ) : (
                    <span className="bv-empty-body">(empty)</span>
                  )}
                </div>
              </div>
            );
          })}
        </div>
        {headings.length > 0 && (
          <BookToc headings={headings} narrowOpen={narrowTocOpen} onNavigated={closeNarrowToc} />
        )}
      </div>
    </div>
  );
}
