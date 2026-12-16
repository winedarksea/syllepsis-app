// The graph's floating tools along the bottom edge: a Key button (the legend, in a sheet, so it
// no longer covers the titles near the bottom) on the left and the zoom group on the right. The
// canvas measures this bar and keeps fitted notes and placed titles above it.

import { useState, type RefObject } from 'react';
import { Dialog } from '../components/Dialog';
import { Icon } from '../components/Icon';

const TOOL_ICON_SIZE = 20;

interface GraphCanvasToolsProps {
  toolsRef: RefObject<HTMLDivElement | null>;
  showPriorRelationships: boolean;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onFit: () => void;
}

export function GraphCanvasTools({ toolsRef, showPriorRelationships, onZoomIn, onZoomOut, onFit }: GraphCanvasToolsProps) {
  const [keyOpen, setKeyOpen] = useState(false);
  return (
    <>
      <div className="gv-canvas-tools" ref={toolsRef}>
        <button
          type="button"
          className="gv-tool-pod gv-key-button"
          aria-haspopup="dialog"
          aria-expanded={keyOpen}
          onClick={() => setKeyOpen(true)}
        >
          <Icon name="legend_toggle" size={TOOL_ICON_SIZE} />
          Key
        </button>
        <div className="gv-tool-pod gv-camera-controls" role="group" aria-label="Graph zoom controls">
          <button type="button" title="Zoom out" aria-label="Zoom out" onClick={onZoomOut}><Icon name="remove" size={TOOL_ICON_SIZE} /></button>
          <button type="button" title="Zoom in" aria-label="Zoom in" onClick={onZoomIn}><Icon name="add" size={TOOL_ICON_SIZE} /></button>
          <button type="button" title="Fit graph" aria-label="Fit graph" onClick={onFit}><Icon name="fit_screen" size={TOOL_ICON_SIZE} /></button>
        </div>
      </div>
      <Dialog
        open={keyOpen}
        onClose={() => setKeyOpen(false)}
        title="Graph key"
        size="sm"
        sheet
        actions={<button type="button" className="btn btn--primary" onClick={() => setKeyOpen(false)}>Done</button>}
      >
        <ul className="gv-key-list">
          <li><i className="gv-legend-line link" />Linked in a note’s text</li>
          <li><i className="gv-legend-line semantic" />Similar in meaning</li>
          {showPriorRelationships && <li><i className="gv-legend-line prior" />Order in the book</li>}
          <li><i className="gv-legend-region" />Cluster</li>
          <li><i className="gv-legend-node outlier" />Outlier</li>
          <li><i className="gv-legend-node no-signal" />No meaning signal yet</li>
        </ul>
      </Dialog>
    </>
  );
}
