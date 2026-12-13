import { useCallback, useEffect, useEffectEvent, useRef } from 'react';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { isTauri, type PluginListener } from '@tauri-apps/api/core';
import { useStore } from '../lib/store';
import { trailWithNextStopChecked } from '../lib/readingTrailStopCheck';
import { useReadingTrailPosition, type ReadingTrailPositionSource } from './useReadingTrailPosition';

export type RegisterMenuDismissal = (dismiss: () => void) => () => void;

export function useNoteBackNavigation(
  persistBeforeLeaving: () => Promise<boolean>,
  closeEditor: () => void,
  dismissTransientPanel: () => boolean,
  /** The open note's place, so Back from a note followed out of it can return here. */
  readingTrailPosition: ReadingTrailPositionSource,
) {
  useReadingTrailPosition(readingTrailPosition);
  const leaving = useRef(false);
  const menuDismissals = useRef(new Set<() => void>());

  const handleBack = useCallback(async () => {
    if (leaving.current) return;
    leaving.current = true;
    const { editingNoteId, view } = useStore.getState();
    try {
      if (!(await persistBeforeLeaving())) return;
      // A late save or lookup must not close a different note or view opened while it was pending.
      const stillShowsThisNote = () => {
        const current = useStore.getState();
        return current.editingNoteId === editingNoteId && current.view === view;
      };
      if (!stillShowsThisNote()) return;
      const trailBeforeCheck = useStore.getState().readingTrail;
      const checkedTrail = await trailWithNextStopChecked(trailBeforeCheck, editingNoteId);
      if (!stillShowsThisNote()) return;
      if (checkedTrail !== trailBeforeCheck && useStore.getState().readingTrail === trailBeforeCheck) {
        useStore.setState({ readingTrail: checkedTrail });
      }
      closeEditor();
    } finally {
      leaving.current = false;
    }
  }, [closeEditor, persistBeforeLeaving]);

  const registerMenuDismissal: RegisterMenuDismissal = useCallback((dismiss) => {
    const dismissals = menuDismissals.current;
    dismissals.add(dismiss);
    return () => { dismissals.delete(dismiss); };
  }, []);

  const handleAndroidBack = useEffectEvent(() => {
    // Dialogs can hold typed text or have an operation in flight. Their own controls decide when they close.
    if (document.querySelector('dialog[open], [role="dialog"][aria-modal="true"], [role="alertdialog"][aria-modal="true"]')) return;
    const drawer = document.querySelector('.workspace.mobile-sidebar-open');
    if (drawer) {
      useStore.getState().setSidebarOpen(false);
      return;
    }
    const dismissMenu = Array.from(menuDismissals.current).at(-1);
    if (dismissMenu) {
      dismissMenu();
      return;
    }
    if (!dismissTransientPanel()) void handleBack();
  });

  useEffect(() => {
    if (!isTauri() || !/Android/i.test(navigator.userAgent)) return;

    let active = true;
    let listener: PluginListener | undefined;
    const reportListenerError = (error: unknown) => console.warn('Note Android Back listener:', error);
    void onBackButtonPress(() => { if (active) handleAndroidBack(); })
      .then((subscription) => {
        if (!active) return subscription.unregister();
        listener = subscription;
      })
      .catch(reportListenerError);

    return () => {
      active = false;
      void listener?.unregister().catch(reportListenerError);
    };
  }, []);

  return { handleBack, registerMenuDismissal };
}
