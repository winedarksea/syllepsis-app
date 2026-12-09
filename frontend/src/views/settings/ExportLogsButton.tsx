// Settings → Diagnostics "Export logs": zips the app's log files to a place the user picks.
// The save dialog yields a filesystem path on desktop and a content:// URI on Android; the backend
// writes either (same path as book exports). Logs carry no note text or credentials.

import { useState } from 'react';
import { save as saveDialog } from '@tauri-apps/plugin-dialog';
import { api } from '../../lib/api';

function defaultLogArchiveName(now: Date): string {
  return `syllepsis-logs-${now.toISOString().slice(0, 10)}.zip`;
}

export function ExportLogsButton({ onError }: { onError: (error: unknown) => void }) {
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<string | null>(null);

  const exportLogs = async () => {
    setBusy(true);
    setFeedback(null);
    try {
      // Inside the try: the dialog itself can reject (e.g. no picker on the platform).
      const path = await saveDialog({
        title: 'Export logs',
        defaultPath: defaultLogArchiveName(new Date()),
        filters: [{ name: 'Zip archive', extensions: ['zip'] }],
      });
      if (!path || typeof path !== 'string') return;
      const fileCount = await api.exportLogs(path);
      setFeedback(`Exported ${fileCount} log file${fileCount !== 1 ? 's' : ''}.`);
    } catch (error) {
      onError(error);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="sv-export-logs">
      <p className="sv-hint">
        Save the app’s recent logs as a zip to attach to a bug report. Logs never include note text,
        titles, or account credentials.
      </p>
      <button className="sv-btn" disabled={busy} onClick={exportLogs}>Export logs</button>
      {feedback && <p className="sv-connection-feedback success">{feedback}</p>}
    </div>
  );
}
