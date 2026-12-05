// Gates PIN-lock's "remember on this device" release behind an OS biometric/device-credential
// prompt on mobile (privacy-security.md "PIN-Locked Notes"). `tauri-plugin-biometric` only has an
// Android/iOS backend (no desktop plugin registered at all — see the Cargo.toml comment on that
// dependency), so on desktop `checkStatus()` throws and the caller proceeds straight to
// `unlockBookWithDeviceCredential`, matching desktop's story where the OS keychain prompt is itself
// the trust boundary. On mobile, a failing biometric bridge must not release the remembered key,
// so every error there is treated as a failed gate.

// The frontend has no platform helper (`@tauri-apps/plugin-os` is not a dependency), and mobile
// WebViews identify themselves in the UA, so the UA is the platform signal used here.
const MOBILE_USER_AGENT_PATTERN = /Android|iPhone|iPad|iPod/i;

function isMobilePlatform(): boolean {
  return MOBILE_USER_AGENT_PATTERN.test(navigator.userAgent);
}

/** Resolves `true` if it's safe to proceed with the remembered-key unlock: either the platform
 * has no biometric gate (desktop — `checkStatus` throws, since the plugin isn't registered
 * there), the mobile sensor is absent (`isAvailable: false`, a documented no-gate case), or the
 * user passed the prompt. Resolves `false` when the user failed or cancelled the prompt, or when
 * any biometric call fails on mobile (fail closed: the PIN path remains available). */
export async function passBiometricGateIfAvailable(reason: string): Promise<boolean> {
  let plugin: typeof import('@tauri-apps/plugin-biometric');
  try {
    plugin = await import('@tauri-apps/plugin-biometric');
    const status = await plugin.checkStatus();
    if (!status.isAvailable) return true;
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
