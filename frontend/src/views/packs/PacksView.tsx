// Knowledge packs (Phase 6, core-concepts.md): save part of this book, or all of it, as a file to
// share, or bring one in, either into this book or as a new one.

import { useState } from 'react';
import { PageHeader } from '../../components/PageHeader';
import { SegmentedChoice } from '../../components/SegmentedChoice';
import { PackExportPanel } from './PackExportPanel';
import { PackImportPanel } from './PackImportPanel';
import '../../components/ValueRow.css';
import './PacksView.css';

type PackDirection = 'export' | 'import';

const PACK_DIRECTIONS = [
  { value: 'export', label: 'Export' },
  { value: 'import', label: 'Import' },
] as const satisfies readonly { value: PackDirection; label: string }[];

export function PacksView() {
  const [direction, setDirection] = useState<PackDirection>('export');
  return (
    <div className="packs-view">
      <PageHeader title="Knowledge Packs" />
      <div className="packs-view__scroll">
        <div className="packs-view__column">
          <SegmentedChoice
            label="Export or import"
            labelHidden
            options={PACK_DIRECTIONS}
            value={direction}
            onChange={setDirection}
          />
          {/* Both stay mounted, so looking at the other side does not lose a half-made choice. */}
          <div hidden={direction !== 'export'}><PackExportPanel shown={direction === 'export'} /></div>
          <div hidden={direction !== 'import'}><PackImportPanel /></div>
        </div>
      </div>
    </div>
  );
}
