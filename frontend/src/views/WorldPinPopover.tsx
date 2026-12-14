import { useEffect, useRef, useState } from 'react';
import { copyTextToClipboard } from '../lib/clipboard';
import { useBackLayer } from '../lib/backLayers';
import { listenForOutsidePress } from '../lib/outsidePress';

interface Props {
  token: string;
  /** Viewport position of the tap that dropped the pin. */
  anchor: { clientX: number; clientY: number };
  onClose: () => void;
}

/** Floating card for a temporary map pin: shows its `loc:` token and copies it. */
export function WorldPinPopover({ token, anchor, onClose }: Props) {
  const popoverRef = useRef<HTMLDivElement>(null);
  const [copyState, setCopyState] = useState<'idle' | 'copied' | 'failed'>('idle');
  // Android Back closes the pin card like Escape.
  useBackLayer(true, onClose);

  useEffect(() => {
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    document.addEventListener('keydown', closeOnEscape);
    const stopListeningForOutsidePress = listenForOutsidePress(
      (target) => !popoverRef.current?.contains(target),
      onClose,
    );
    return () => {
      document.removeEventListener('keydown', closeOnEscape);
      stopListeningForOutsidePress();
    };
  }, [onClose]);

  const copy = async () => {
    setCopyState(await copyTextToClipboard(token) ? 'copied' : 'failed');
  };

  return (
    <div
      ref={popoverRef}
      className="wv-pin-popover"
      role="dialog"
      aria-label="Map location"
      style={{ left: anchor.clientX, top: anchor.clientY }}
    >
      <code>{token}</code>
      <button onClick={copy}>
        {copyState === 'copied' ? 'Copied' : copyState === 'failed' ? 'Copy failed' : 'Copy'}
      </button>
    </div>
  );
}
