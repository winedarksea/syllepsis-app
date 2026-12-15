// "Copy link to Trial 17" beside one passage of a search hit. Its name says where the link goes:
// the passage's section, or "Copy note link" (with a visible "Note") when the section cannot be
// named safely (lib/passageLinks.ts).

import type { KeyboardEvent } from 'react';
import { Icon } from '../../components/Icon';
import { wholeNoteLinkExplanation } from '../../lib/passageLinks';
import { showToast } from '../../lib/toastStore';
import { usePassageLinkTarget } from '../../lib/usePassageLinkTarget';
import type { SearchHit, SearchHitPassage } from '../../types';
import { copySearchHitPassageLink } from './searchHitLinks';

const PASSAGE_LINK_ICON_SIZE_PX = 16;
const COPY_NOTE_LINK_LABEL = 'Copy note link';

interface SearchPassageLinkButtonProps {
  hit: SearchHit;
  passage: SearchHitPassage;
  tabbable: boolean;
  /** Keys other than Enter (arrows move between rows). */
  onRowKeyDown: (event: KeyboardEvent<HTMLElement>) => void;
  onFocus: () => void;
}

export function SearchPassageLinkButton({ hit, passage, tabbable, onRowKeyDown, onFocus }: SearchPassageLinkButtonProps) {
  const { target, isConfirmed, confirmTarget } = usePassageLinkTarget(hit.note_id, passage);
  if (!target) return null;

  const copyLink = async () => {
    // Copied without waiting when already confirmed: some WebViews allow the clipboard only
    // directly in the press. The check still runs: after a failed read it tries again, and the
    // button names the section for the next press.
    const confirming = confirmTarget();
    const confirmedTarget = isConfirmed ? target : await confirming;
    if (!confirmedTarget) return;
    if (confirmedTarget.kind === 'note' && target.kind === 'section') {
      // The button still named the section when it was pressed, so a note link is offered, not copied.
      showToast({
        kind: 'info',
        message: wholeNoteLinkExplanation(confirmedTarget),
        action: { label: COPY_NOTE_LINK_LABEL, onAction: () => { void copySearchHitPassageLink(hit, confirmedTarget); } },
      });
      return;
    }
    await copySearchHitPassageLink(hit, confirmedTarget);
  };

  const linksToSection = target.kind === 'section';
  return (
    <button
      type="button"
      className={`btn btn--ghost btn--sm sv-passage-link${linksToSection ? ' btn--icon' : ''}`}
      tabIndex={tabbable ? 0 : -1}
      aria-label={linksToSection ? `Copy link to ${target.heading}` : COPY_NOTE_LINK_LABEL}
      title={linksToSection ? `Copy link to “${target.heading}”` : wholeNoteLinkExplanation(target)}
      onPointerEnter={() => { void confirmTarget(); }}
      onFocus={() => { onFocus(); void confirmTarget(); }}
      onKeyDown={(event) => { if (event.key !== 'Enter') onRowKeyDown(event); }}
      onClick={() => { void copyLink(); }}
    >
      <Icon name="link" size={PASSAGE_LINK_ICON_SIZE_PX} />
      {!linksToSection && 'Note'}
    </button>
  );
}
