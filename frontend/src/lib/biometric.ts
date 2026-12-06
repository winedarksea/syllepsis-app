// Gates PIN-lock's "remember on this device" release behind an OS biometric/device-credential
// prompt on mobile (privacy-security.md "PIN-Locked Notes"). `tauri-plugin-biometric` only has an
// Android/iOS backend (no desktop plugin registered at all — see the Cargo.toml comment on that
// dependency), so on desktop `checkStatus()` throws and the caller proceeds straight to
// `unlockBookWithDeviceCredential`, matching desktop's story where the OS keychain prompt is itself
// the trust boundary. On mobile the remembered key is never released without a passed check: a
// failing bridge, an unavailable status (no sensor, not enrolled, lockout) or a failed prompt all
// fail the gate, and the user unlocks with the PIN in the same modal instead (decided 2026-12-05).

// The frontend has no platform helper (`@tauri-apps/plugin-os` is not a dependency), and mobile
// WebViews identify themselves in the UA, so the UA is the platform signal used here.
const MOBILE_USER_AGENT_PATTERN = /Android|iPhone|iPad|iPod/i;

function isMobilePlatform(): boolean {
  return MOBILE_USER_AGENT_PATTERN.test(navigator.userAgent);
}

/** Resolves `true` if it's safe to proceed with the remembered-key unlock: either the platform
 * has no biometric gate (desktop — `checkStatus` throws, since the plugin isn't registered
 * there) or the user passed the prompt. Resolves `false` on mobile whenever no check passed:
 * the user failed or cancelled the prompt, `checkStatus` reports biometrics unavailable (no
 * sensor, not enrolled, lockout; the plugin resolves these rather than throwing), or any
 * biometric call fails. The PIN path remains available in every `false` case. */
export async function passBiometricGateIfAvailable(reason: string): Promise<boolean> {
  let plugin: typeof import('@tauri-apps/plugin-biometric');
  try {
    plugin = await import('@tauri-apps/plugin-biometric');
    const status = await plugin.checkStatus();
    if (!status.isAvailable) return !isMobilePlatform();
  } catch {
    return !isMobilePlatform();
  }
  try {
    await plugin.authenticate(reason, { allowDeviceCredential: true });
    return true;
  } catch {
    return false;
  }
}
