// Preview, then Import. One of them is the primary button at a time (see importPrimaryAction), and
// Import appears only once there is something to import.

import { Icon } from '../../components/Icon';
import { noteCountText } from '../../lib/noteCountText';
import type { PluginDescriptor } from '../../types';
import { TEXT_SOURCE } from './ImportControls';
import type { ImportPrimaryAction } from './importPreviewBasis';

interface ImportActionsProps {
  source: string;
  activePlugin: PluginDescriptor | null;
  hasPreview: boolean;
  previewDisabled: boolean;
  onPreviewText: () => void;
  onChoosePluginFile: () => void;
  commitDisabled: boolean;
  commitCount: number;
  onCommit: () => void;
  primaryAction: ImportPrimaryAction;
}

export function ImportActions({
  source, activePlugin, hasPreview, previewDisabled, onPreviewText, onChoosePluginFile,
  commitDisabled, commitCount, onCommit, primaryAction,
}: ImportActionsProps) {
  const previewsText = source === TEXT_SOURCE;
  return (
    <div className="ti-actions">
      <button
        type="button"
        className={primaryAction === 'preview' ? 'btn btn--primary' : 'btn'}
        disabled={previewDisabled}
        onClick={previewsText ? onPreviewText : onChoosePluginFile}
      >
        <Icon name={previewsText ? 'visibility' : 'folder_open'} size={18} />
        {/* A plugin previews the file it is given, so choosing one is the preview. */}
        <span>{previewsText ? 'Preview import' : `Choose ${activePlugin?.name ?? 'file'}`}</span>
      </button>
      {hasPreview && (
        <button
          type="button"
          className={primaryAction === 'commit' ? 'btn btn--primary' : 'btn'}
          disabled={commitDisabled}
          onClick={onCommit}
        >
          <Icon name="upload_file" size={18} />
          <span>Import {noteCountText(commitCount)}</span>
        </button>
      )}
    </div>
  );
}
