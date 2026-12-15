// On Search before anything is typed: other apps can search this book too. Points to the
// read-only Local Search API settings, which are otherwise easy to miss.

import { openSettingsSection, SETTINGS_SECTION_IDS } from '../../lib/settingsSectionRequest';
import './LocalSearchApiHint.css';

export function LocalSearchApiHint() {
  return (
    <p className="sv-api-hint">
      Other apps on this device can search your notes too, read-only, once you turn it on.{' '}
      <button
        type="button"
        className="btn btn--ghost btn--sm"
        onClick={() => openSettingsSection(SETTINGS_SECTION_IDS.localSearchApi)}
      >
        Local Search API settings
      </button>
    </p>
  );
}
