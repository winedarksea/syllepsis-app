import type { TextImportPreview } from '../../types';
import { StalePreviewNotice } from './ImportRecoveryPanel';
import type { ImportPreviewSection } from './importSectionIndex';
import './ImportPreviewHeader.css';
import { frontmatterSummary } from './textImportDefaults';

interface ImportPreviewHeaderProps {
  preview: TextImportPreview;
  /** Notes the next Import would send. */
  readyCount: number;
  commitLockReason: string | null;
  previewIsStale: boolean;
  staleNoticeOwnsPrimaryAction: boolean;
  busy: boolean;
  onRefreshStalePreview: () => void;
  onKeepStalePreview: () => void;
}

/** Counts, file-level frontmatter, and the lock and staleness notices above the scrolling list. */
export function ImportPreviewHeader({
  preview, readyCount, commitLockReason, previewIsStale, staleNoticeOwnsPrimaryAction, busy,
  onRefreshStalePreview, onKeepStalePreview,
}: ImportPreviewHeaderProps) {
  const frontmatter = frontmatterSummary(preview.frontmatter);
  return (
    <>
      <div className="ti-preview-header">
        <div>
          <h3>Preview</h3>
          <p>
            {readyCount} note{readyCount === 1 ? '' : 's'} ready.{' '}
            {preview.categories.length} detected section{preview.categories.length === 1 ? '' : 's'}.
          </p>
          {frontmatter && (
            <>
              <p className="ti-frontmatter-summary">Frontmatter: {frontmatter}</p>
              <p className="ti-frontmatter-summary">
                Tags and dates apply to every note. Status and aliases apply to the first
                note only.
              </p>
            </>
          )}
          {commitLockReason && <p className="ti-warning">{commitLockReason}</p>}
        </div>
      </div>

      {previewIsStale && (
        <StalePreviewNotice
          busy={busy}
          ownsPrimaryAction={staleNoticeOwnsPrimaryAction}
          onRefresh={onRefreshStalePreview}
          onKeep={onKeepStalePreview}
        />
      )}
    </>
  );
}

/** The section index and preview-wide warnings, at the top of the scrolling list. */
export function ImportPreviewSections({ preview, sections, onJumpToSection }: {
  preview: TextImportPreview;
  /** Empty when the preview is grouped: its group list is the index. */
  sections: ImportPreviewSection[];
  onJumpToSection: (section: ImportPreviewSection) => void;
}) {
  return (
    <>
      {sections.length > 0 && (
        <nav className="ti-category-row ti-section-index" aria-label="Sections in this preview">
          {sections.map((section) => (
            <button
              key={section.label}
              type="button"
              className="ti-chip ti-section-index-entry"
              title={`Go to ${section.label}`}
              onClick={() => onJumpToSection(section)}
            >
              {section.label}
              <span className="ti-section-index-count">{section.noteCount}</span>
            </button>
          ))}
        </nav>
      )}

      {preview.warnings.map((warning) => (
        <div key={warning} className="ti-warning">{warning}</div>
      ))}
    </>
  );
}
