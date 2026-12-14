import { Icon } from '../components/Icon';
import { useMediaQuery } from '../lib/useMediaQuery';
import { WORLD_MAX_ZOOM, WORLD_MIN_ZOOM, WORLD_ZOOM_BUTTON_FACTOR } from './worldStageConfig';

const COARSE_POINTER_QUERY = '(pointer: coarse)';

/** Zoom steps under the map. At 1× the right side teaches the gesture; once zoomed it offers
 * Reset view instead, since there is then something to undo. */
export function WorldCameraBar({ zoom, cursorLabel, onZoomBy, onResetView }: {
  zoom: number;
  /** Coordinate under the mouse, desktop only. */
  cursorLabel: string | null;
  onZoomBy: (factor: number) => void;
  onResetView: () => void;
}) {
  const coarsePointer = useMediaQuery(COARSE_POINTER_QUERY);
  const zoomedIn = zoom > WORLD_MIN_ZOOM;
  return (
    <div className="wv-camera-bar">
      <div className="wv-zoom-steps" role="group" aria-label="Zoom">
        <button
          type="button"
          className="btn btn--ghost btn--icon"
          aria-label="Zoom out"
          disabled={!zoomedIn}
          onClick={() => onZoomBy(1 / WORLD_ZOOM_BUTTON_FACTOR)}
        >
          <Icon name="remove" size={18} />
        </button>
        <span className="wv-zoom-level">{Number(zoom.toFixed(1))}×</span>
        <button
          type="button"
          className="btn btn--ghost btn--icon"
          aria-label="Zoom in"
          disabled={zoom >= WORLD_MAX_ZOOM}
          onClick={() => onZoomBy(WORLD_ZOOM_BUTTON_FACTOR)}
        >
          <Icon name="add" size={18} />
        </button>
      </div>
      {cursorLabel && <code className="wv-cursor-coordinate">{cursorLabel}</code>}
      {zoomedIn ? (
        <button type="button" className="btn btn--ghost wv-text-action" onClick={onResetView}>
          <Icon name="fit_screen" size={18} /> Reset view
        </button>
      ) : (
        <span className="wv-zoom-hint">{coarsePointer ? 'Pinch to zoom' : 'Scroll to zoom'}</span>
      )}
    </div>
  );
}
