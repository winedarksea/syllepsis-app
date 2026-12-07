// "Where should the book folder go?" for the book wizards. Desktop shows a folder picker; phones
// have none, so the book goes in the app's own books folder and the field says what that means.

import { useEffect } from 'react';
import { usePlatformBooksFolder } from './lib/platformBooksFolder';

export const PLATFORM_BOOKS_FOLDER_NOTICE =
  'Saved in this app’s storage on the phone. Uninstalling the app deletes it, so set up sync to keep a copy.';

interface BookParentFolderFieldProps {
  parentPath: string;
  setParentPath: (path: string) => void;
  onChooseParent: () => void;
  onError: (message: string) => void;
}

export function BookParentFolderField({ parentPath, setParentPath, onChooseParent, onError }: BookParentFolderFieldProps) {
  const platformBooksFolder = usePlatformBooksFolder(onError);
  useEffect(() => {
    if (platformBooksFolder) setParentPath(platformBooksFolder);
  }, [platformBooksFolder, setParentPath]);

  if (platformBooksFolder) {
    return (
      <div className="wizard-field">
        <span>Location</span>
        <span className="wizard-hint">{PLATFORM_BOOKS_FOLDER_NOTICE}</span>
      </div>
    );
  }
  return (
    <label className="wizard-field">
      <span>Parent folder</span>
      <div className="path-picker">
        <input value={parentPath} readOnly placeholder="Choose a folder" />
        <button
          type="button"
          className="picker-btn picker-btn-secondary"
          onClick={onChooseParent}
          disabled={platformBooksFolder === undefined}
        >
          Choose...
        </button>
      </div>
    </label>
  );
}
