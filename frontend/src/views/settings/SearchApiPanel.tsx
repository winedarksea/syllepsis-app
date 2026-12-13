// Settings → Local Search API: turn the localhost server on, copy its token and URLs, and see
// what it offers (tools, visible notes, a sample result).

import { useCallback, useState } from 'react';
import { api } from '../../lib/api';
import { copyTextToClipboard } from '../../lib/clipboard';
import { describeError } from '../../lib/describeError';
import type { SearchApiStatus } from '../../types';
import { Field, Toggle } from './SettingsFields';
import { SearchApiOverviewSection } from './SearchApiOverviewSection';
import './SearchApiPanel.css';

const MCP_CONFIG_INDENT_SPACES = 2;

function mcpClientConfig(status: SearchApiStatus): string {
  if (!status.enabled || !status.token) return '';
  return JSON.stringify(
    { mcpServers: { syllepsis: { url: status.mcp_url, headers: { Authorization: `Bearer ${status.token}` } } } },
    null,
    MCP_CONFIG_INDENT_SPACES,
  );
}

function CopyableValue({ value, children }: { value: string; children?: React.ReactNode }) {
  return (
    <div className="sv-token-row">
      <code className="sv-token">{value}</code>
      <button className="btn btn--sm" type="button" onClick={() => { void copyTextToClipboard(value); }}>Copy</button>
      {children}
    </div>
  );
}

export function SearchApiPanel({
  status,
  onChanged,
  onError,
}: {
  status: SearchApiStatus;
  onChanged: (updated: SearchApiStatus) => void;
  onError: (message: string) => void;
}) {
  const [busy, setBusy] = useState(false);

  const runStatusChange = useCallback(async (change: () => Promise<SearchApiStatus>) => {
    setBusy(true);
    try {
      onChanged(await change());
    } catch (error) {
      onError(describeError(error).summary);
    } finally {
      setBusy(false);
    }
  }, [onChanged, onError]);

  const mcpConfig = mcpClientConfig(status);

  return (
    <div className="sv-subpanel">
      <p className="sv-hint">
        Exposes Syllepsis search over a localhost-only HTTP server. Read-only. Bind address: 127.0.0.1:{status.port}.
      </p>
      <Field label="Enable API" hint="Starts the server on the port below. Off by default.">
        <Toggle
          checked={status.enabled}
          onChange={(enabled) => { if (!busy) void runStatusChange(() => api.setSearchApiEnabled(enabled)); }}
        />
      </Field>

      {status.enabled && status.token && (
        <>
          <Field label="Bearer token" hint="Required on every request. Treat like a password.">
            <CopyableValue value={status.token}>
              <button
                className="btn btn--sm"
                type="button"
                disabled={busy}
                onClick={() => { void runStatusChange(api.regenerateSearchApiToken); }}
              >
                Rotate
              </button>
            </CopyableValue>
          </Field>
          <Field label="REST base URL" hint="All /api/* routes require the bearer token.">
            <CopyableValue value={status.rest_url} />
          </Field>
          <Field label="MCP endpoint" hint="JSON-RPC 2.0. The tools are listed below.">
            <CopyableValue value={status.mcp_url} />
          </Field>
          <Field label="MCP client config" hint="Paste into your MCP client (Claude Desktop, Cursor, etc.).">
            <div className="sv-token-row">
              <code className="sv-token sv-token-config">{mcpConfig}</code>
              <button className="btn btn--sm" type="button" onClick={() => { void copyTextToClipboard(mcpConfig); }}>Copy</button>
            </div>
          </Field>
        </>
      )}

      <SearchApiOverviewSection />
    </div>
  );
}
