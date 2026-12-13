import { useCallback } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import { pickedFileDisplayName } from '../../lib/pickedFileDisplayName';
import type { PluginDescriptor, TextImportOptions, TextImportPreview } from '../../types';
import { TEXT_FILTER } from './textImportDefaults';

interface UseImportPreviewRunnerOptions {
  activePlugin: PluginDescriptor | null;
  sourceText: string;
  options: TextImportOptions;
  confirmDiscardPreviewEdits: () => Promise<boolean>;
  /** Receives the inputs the preview was requested with, so staleness compares against them. */
  applyPreview: (preview: TextImportPreview, basisSourceText: string, basisOptions: TextImportOptions) => void;
  onSourceTextLoaded: (text: string) => void;
  /** A file was picked (path or content:// URI); Import as source prefills from its name. */
  onSourceFilePicked: (picked: string) => void;
  setBusy: (busy: boolean) => void;
  setNotice: (notice: string | null) => void;
  setError: (error: string | null) => void;
}

/** Loading source text and producing previews, from the text box, a text file or a plugin. */
export function useImportPreviewRunner({
  activePlugin, sourceText, options, confirmDiscardPreviewEdits, applyPreview,
  onSourceTextLoaded, onSourceFilePicked, setBusy, setNotice, setError,
}: UseImportPreviewRunnerOptions) {
  const chooseFile = useCallback(async () => {
    const picked = await openDialog({
      multiple: false,
      title: 'Choose text or Markdown file',
      filters: TEXT_FILTER,
    });
    if (!picked || typeof picked !== 'string') return;
    setBusy(true);
    try {
      const text = await api.readTextImportFile(picked);
      onSourceTextLoaded(text);
      onSourceFilePicked(picked);
      setNotice(`Loaded ${pickedFileDisplayName(picked)}.`);
      setError(null);
    } catch (e) {
      setError(describeError(e).summary);
    } finally {
      setBusy(false);
    }
  }, [onSourceFilePicked, onSourceTextLoaded, setBusy, setError, setNotice]);

  const choosePluginFile = useCallback(async () => {
    if (!activePlugin) return;
    if (!(await confirmDiscardPreviewEdits())) return;
    const exts = activePlugin.import_extensions.length > 0 ? activePlugin.import_extensions : ['*'];
    const picked = await openDialog({
      multiple: false,
      title: `Choose a ${activePlugin.name} file`,
      filters: [{ name: activePlugin.name, extensions: exts }, { name: 'All files', extensions: ['*'] }],
    });
    if (!picked || typeof picked !== 'string') return;
    setBusy(true);
    try {
      const nextPreview = await api.previewPluginImport(activePlugin.id, picked, options);
      applyPreview(nextPreview, '', options);
      onSourceFilePicked(picked);
      setError(null);
      setNotice(
        `${activePlugin.name}: previewed ${nextPreview.items.length} note${nextPreview.items.length === 1 ? '' : 's'} from ${pickedFileDisplayName(picked)}.`,
      );
    } catch (e) {
      setError(describeError(e).summary);
    } finally {
      setBusy(false);
    }
  }, [activePlugin, applyPreview, confirmDiscardPreviewEdits, onSourceFilePicked, options, setBusy, setError, setNotice]);

  const runPreview = useCallback(async () => {
    if (!sourceText.trim()) {
      setError('Paste or choose text before previewing.');
      return;
    }
    if (!(await confirmDiscardPreviewEdits())) return;
    setBusy(true);
    try {
      const nextPreview = await api.previewTextImport(sourceText, options);
      applyPreview(nextPreview, sourceText, options);
      setError(null);
      setNotice(`Previewed ${nextPreview.items.length} note${nextPreview.items.length === 1 ? '' : 's'}.`);
    } catch (e) {
      setError(describeError(e).summary);
    } finally {
      setBusy(false);
    }
  }, [applyPreview, confirmDiscardPreviewEdits, options, setBusy, setError, setNotice, sourceText]);

  return { chooseFile, choosePluginFile, runPreview };
}
