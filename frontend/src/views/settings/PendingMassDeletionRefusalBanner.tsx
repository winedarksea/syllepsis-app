// A persistent "sync paused" banner per cloud provider. Background passes emit a refusal only when
// it changes (and an event may reach no listener), and the dialog can be cancelled, so the backend
// keeps the latest unanswered refusal per provider and this banner shows it until a pass succeeds
// or the sync state is forgotten. "Review" reopens the mass-deletion dialog with it.

import { useStore } from '../../lib/store';
import { useMassDeletionRefusalStore } from '../../lib/massDeletionRefusalStore';
import type { MassDeletionRefusal } from '../../types';

export function PendingMassDeletionRefusalBanner({ refusal }: { refusal: MassDeletionRefusal | undefined }) {
  if (!refusal) return null;
  const deletionCount = refusal.local_deletion_count + refusal.remote_deletion_count;
  const review = () => {
    useMassDeletionRefusalStore.getState().openRefusal(
      refusal,
      { kind: 'cloud', provider: refusal.provider },
      useStore.getState().book?.path ?? null,
    );
  };
  return (
    <div className="sv-pending-refusal" role="status">
      <span>
        Sync paused: {deletionCount === 1 ? '1 deletion needs' : `${deletionCount} deletions need`} confirmation.
      </span>
      <button className="sv-btn" onClick={review}>Review</button>
    </div>
  );
}
