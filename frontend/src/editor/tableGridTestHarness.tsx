// Shared test harness for TableGridEditor: owns the rows as the real callers do (a table note's
// cell state, a pipe table's node) and reports each applied edit to `onRows`.

import { useState } from 'react';
import { vi } from 'vitest';
import { TableGridEditor } from './TableGridEditor';
import type { TableColumnChange } from './tableGridOperations';

export function GridHarness({ initialRows, readOnly = false, onRows, onColumnChange, variant }: {
  initialRows: string[][];
  readOnly?: boolean;
  onRows: (rows: string[][]) => void;
  onColumnChange?: (change: TableColumnChange | undefined) => void;
  variant?: 'note' | 'inline';
}) {
  const [rows, setRows] = useState(initialRows);
  return (
    <TableGridEditor
      rows={rows}
      variant={variant}
      readOnly={readOnly}
      updateRows={(transform, columnChange) => {
        onColumnChange?.(columnChange);
        setRows((previous) => {
          const next = transform(previous);
          onRows(next);
          return next;
        });
      }}
      onPasteError={vi.fn()}
    />
  );
}
