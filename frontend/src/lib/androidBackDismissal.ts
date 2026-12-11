import { onBackButtonPress } from '@tauri-apps/api/app';
import { isTauri, type PluginListener } from '@tauri-apps/api/core';

/** OverflowMenu `registerDismissal` for views without their own Back stack: while the menu is
 *  open, Android Back closes it instead of leaving the view. Tauri owns system Back, so the
 *  listener exists only while open and normal Back resumes once it is unregistered. */
export function registerAndroidBackDismissal(dismiss: () => void): () => void {
  if (!isTauri() || !/Android/i.test(navigator.userAgent)) return () => {};
  let active = true;
  let listener: PluginListener | undefined;
  const reportBackListenerError = (error: unknown) => console.warn('Menu Android Back listener:', error);
  void onBackButtonPress(() => { if (active) dismiss(); })
    .then((subscription) => {
      if (!active) return subscription.unregister();
      listener = subscription;
    })
    .catch(reportBackListenerError);
  return () => {
    active = false;
    void listener?.unregister().catch(reportBackListenerError);
  };
}
