import { useStore } from './lib/store';
import { useCloudReconnectNoticeStore } from './lib/cloudReconnectNotice';

/** Non-modal "<provider> needs reconnecting" notices from background sync, linking to Settings. */
export function CloudReconnectNoticeBanner() {
  const visibleNotices = useCloudReconnectNoticeStore((s) => s.visibleNotices);
  const dismissReconnectNotice = useCloudReconnectNoticeStore((s) => s.dismissReconnectNotice);
  const setView = useStore((s) => s.setView);
  return (
    <>
      {visibleNotices.map((notice) => (
        <div key={notice.provider} className="workspace-notice-banner" role="status">
          <div className="workspace-notice-banner-text">
            {notice.display_name} needs reconnecting. Sync with it is paused until you reconnect.
          </div>
          <button
            type="button"
            className="btn btn--sm"
            onClick={() => {
              dismissReconnectNotice(notice.provider);
              setView('settings');
            }}
          >
            Open Settings
          </button>
          <button type="button" className="btn btn--sm" onClick={() => dismissReconnectNotice(notice.provider)}>Dismiss</button>
        </div>
      ))}
    </>
  );
}
