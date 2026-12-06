import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const biometricPluginMock = vi.hoisted(() => ({
  checkStatus: vi.fn(),
  authenticate: vi.fn(),
}));

vi.mock('@tauri-apps/plugin-biometric', () => biometricPluginMock);

import { passBiometricGateIfAvailable } from './biometric';

const ANDROID_USER_AGENT =
  'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Mobile Safari/537.36';
const IPHONE_USER_AGENT =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148';
const DESKTOP_USER_AGENT =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15';

function setUserAgent(userAgent: string) {
  Object.defineProperty(window.navigator, 'userAgent', { value: userAgent, configurable: true });
}

describe('passBiometricGateIfAvailable', () => {
  beforeEach(() => {
    biometricPluginMock.checkStatus.mockReset();
    biometricPluginMock.authenticate.mockReset();
  });

  afterEach(() => {
    delete (window.navigator as { userAgent?: string }).userAgent;
  });

  it('lets desktop through when the biometric plugin is not registered', async () => {
    setUserAgent(DESKTOP_USER_AGENT);
    biometricPluginMock.checkStatus.mockRejectedValue(new Error('plugin biometric not found'));

    await expect(passBiometricGateIfAvailable('Unlock this book')).resolves.toBe(true);
    expect(biometricPluginMock.authenticate).not.toHaveBeenCalled();
  });

  it('fails closed on Android when checkStatus throws', async () => {
    setUserAgent(ANDROID_USER_AGENT);
    biometricPluginMock.checkStatus.mockRejectedValue(new Error('native bridge error'));

    await expect(passBiometricGateIfAvailable('Unlock this book')).resolves.toBe(false);
    expect(biometricPluginMock.authenticate).not.toHaveBeenCalled();
  });

  it('fails closed on iOS when checkStatus throws', async () => {
    setUserAgent(IPHONE_USER_AGENT);
    biometricPluginMock.checkStatus.mockRejectedValue(new Error('native bridge error'));

    await expect(passBiometricGateIfAvailable('Unlock this book')).resolves.toBe(false);
  });

  // Any unavailable status on mobile (no sensor, not enrolled, lockout) sends the user to the PIN:
  // the remembered key is never released without a passed check.
  it.each([
    ['no sensor', ANDROID_USER_AGENT, { isAvailable: false, biometryType: 0, errorCode: 'biometryNotAvailable' }],
    ['no sensor, no error code', ANDROID_USER_AGENT, { isAvailable: false, biometryType: 0 }],
    ['lockout', IPHONE_USER_AGENT, { isAvailable: false, biometryType: 2, errorCode: 'biometryLockout', error: 'locked' }],
    ['not enrolled', IPHONE_USER_AGENT, { isAvailable: false, biometryType: 2, errorCode: 'biometryNotEnrolled' }],
  ])('fails closed on mobile when biometrics are unavailable (%s)', async (_label, userAgent, status) => {
    setUserAgent(userAgent);
    biometricPluginMock.checkStatus.mockResolvedValue(status);

    await expect(passBiometricGateIfAvailable('Unlock this book')).resolves.toBe(false);
    expect(biometricPluginMock.authenticate).not.toHaveBeenCalled();
  });

  it('lets desktop through when the plugin reports biometrics unavailable', async () => {
    setUserAgent(DESKTOP_USER_AGENT);
    biometricPluginMock.checkStatus.mockResolvedValue({ isAvailable: false, biometryType: 0 });

    await expect(passBiometricGateIfAvailable('Unlock this book')).resolves.toBe(true);
  });

  it('passes on mobile when the user authenticates', async () => {
    setUserAgent(IPHONE_USER_AGENT);
    biometricPluginMock.checkStatus.mockResolvedValue({ isAvailable: true, biometryType: 2 });
    biometricPluginMock.authenticate.mockResolvedValue(undefined);

    await expect(passBiometricGateIfAvailable('Unlock this book')).resolves.toBe(true);
    expect(biometricPluginMock.authenticate).toHaveBeenCalledWith('Unlock this book', {
      allowDeviceCredential: true,
    });
  });

  it('fails on mobile when the user cancels or fails the prompt', async () => {
    setUserAgent(ANDROID_USER_AGENT);
    biometricPluginMock.checkStatus.mockResolvedValue({ isAvailable: true, biometryType: 1 });
    biometricPluginMock.authenticate.mockRejectedValue(new Error('userCancel'));

    await expect(passBiometricGateIfAvailable('Unlock this book')).resolves.toBe(false);
  });
});
