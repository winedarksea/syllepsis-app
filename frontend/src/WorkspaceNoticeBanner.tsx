import { useStore } from './lib/store';
import { useWorkspaceNoticeStore } from './workspaceNoticeStore';

/** Shows the pending workspace notice when it belongs to the open book. */
export function WorkspaceNoticeBanner() {
  const bookPath = useStore((s) => s.book?.path);
  const notice = useWorkspaceNoticeStore((s) => s.notice);
  const dismiss = useWorkspaceNoticeStore((s) => s.dismissWorkspaceNotice);
  if (!notice || notice.bookPath !== bookPath) return null;
  return (
    <div className="workspace-notice-banner" role="status">
      <div className="workspace-notice-banner-text">{notice.message}</div>
      <button type="button" className="btn btn--sm" onClick={dismiss}>Dismiss</button>
    </div>
  );
}
