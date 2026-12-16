import { useEffect, useId, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type ReactNode, type RefObject } from 'react';
import { Icon } from '../components/Icon';
import { OverflowMenu, type OverflowMenuEntry } from '../components/OverflowMenu';
import { APP_SHORTCUTS, labelWithShortcut } from '../lib/appShortcuts';
import type { NoteScreenMode } from '../types';
import { useBackLayer } from '../lib/backLayers';
import { listenForOutsidePress } from '../lib/outsidePress';
import { SaveStatus } from './SaveStatus';
import { resolveSaveStatusState } from './saveStatusState';
import { shouldShowSaveButton, useSaveButtonFocusHandoff } from './useSaveButtonVisibility';
import { useBackDestinationLabel } from './useBackDestinationLabel';
import './EditorHeader.css';

export interface EditorHeaderProps {
  compact: boolean;
  compactTitle?: ReactNode;
  /** Phones while the title field is on screen below: the first row names where Back goes instead. */
  compactBackDestinationShown?: boolean;
  /** Phones: the action row's Details toggle (the note's properties open below the header). */
  compactDetails?: { id: string; open: boolean; onToggle: () => void; toggleRef: RefObject<HTMLButtonElement | null> };
  /** Phones: the formatting tools (Toolbar or table controls) portal into this host on the action
   *  row; null when the note has none to show (Read, Source, pictures, locked notes). */
  attachCompactToolsHost?: ((element: HTMLDivElement | null) => void) | null;
  moreButtonRef?: RefObject<HTMLButtonElement | null>;
  mode: NoteScreenMode;
  modeDisabled: boolean;
  onModeChange: (mode: NoteScreenMode) => void;
  onBack: () => void;
  onPrevious: () => void;
  onNext: () => void;
  hasPrevious: boolean;
  hasNext: boolean;
  previousTitle?: string;
  nextTitle?: string;
  /** Shown as the pressed state of the Find toggle. */
  findOpen?: boolean;
  onFind: () => void;
  commentaryOpen?: boolean;
  onCommentary: () => void;
  commentaryCount: number;
  onFocus: () => void;
  focusMode: boolean;
  dirty: boolean;
  saving: boolean;
  /** The last save failed and none has landed since. */
  saveFailed?: boolean;
  saveFailureMessage?: string | null;
  /** Id of the banner explaining the failure, for the status's aria-describedby. */
  saveFailureDescriptionId?: string;
  onSave: () => void;
  onMerge: () => void;
  mergeDisabled: boolean;
  mergeTitle: string;
  onFork: () => void;
  forkDisabled: boolean;
  forkTitle?: string;
  forking: boolean;
  /** Split and Extract (useNoteStructureActions). */
  structureMenuItems: OverflowMenuEntry[];
  /** Phones: opens the heading picker (wide screens have the rail's outline). */
  onHeadings?: () => void;
  onAiTools: () => void;
  aiToolsDisabledReason?: string;
  onDelete: () => void;
}

const MODE_LABELS = { read: 'Read', edit: 'Edit', source: 'Source' } as const;
const MODES: NoteScreenMode[] = ['read', 'edit', 'source'];

export function EditorHeader(props: EditorHeaderProps) {
  const { compactDetails } = props;
  const [modeMenuOpen, setModeMenuOpen] = useState(false);
  const modeMenuId = useId();
  const modeRoot = useRef<HTMLDivElement>(null);
  const modeTrigger = useRef<HTMLButtonElement>(null);
  const localMoreTrigger = useRef<HTMLButtonElement>(null);
  const moreTrigger = props.moreButtonRef ?? localMoreTrigger;
  const exitFocusButton = useRef<HTMLButtonElement>(null);
  const saveButtonRef = useRef<HTMLButtonElement>(null);
  const saveFailed = props.saveFailed ?? false;
  const showSaveButton = shouldShowSaveButton({ dirty: props.dirty, saving: props.saving, saveFailed });
  const noteSaveButtonActivation = useSaveButtonFocusHandoff(
    showSaveButton,
    saveButtonRef,
    () => moreTrigger.current ?? exitFocusButton.current,
  );
  const { label: backLabel, name: backDestinationName } = useBackDestinationLabel();
  const showBackDestination = props.compact && (props.compactBackDestinationShown ?? false);
  const saveLabelWithKeys = labelWithShortcut('Save', APP_SHORTCUTS.saveNote.id);
  const findLabelWithKeys = labelWithShortcut('Find in note', APP_SHORTCUTS.findInNote.id);

  const showingModeMenu = modeMenuOpen && props.compact && !props.modeDisabled;

  useBackLayer(showingModeMenu, () => {
    setModeMenuOpen(false);
    modeTrigger.current?.focus({ preventScroll: true });
  });

  useEffect(() => {
    if (!showingModeMenu) return;

    const root = modeRoot.current;
    const trigger = modeTrigger.current;
    root?.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus({ preventScroll: true });

    function dismissAndRestoreFocus() {
      setModeMenuOpen(false);
      trigger?.focus({ preventScroll: true });
    }

    function dismissWithEscape(event: KeyboardEvent) {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      event.preventDefault();
      dismissAndRestoreFocus();
    }

    const stopListeningForOutsidePress = listenForOutsidePress(
      (target) => !root?.contains(target),
      () => setModeMenuOpen(false),
    );
    document.addEventListener('keydown', dismissWithEscape);
    return () => {
      stopListeningForOutsidePress();
      document.removeEventListener('keydown', dismissWithEscape);
    };
  }, [showingModeMenu]);

  function handleModeMenuKeyDown(event: ReactKeyboardEvent<HTMLDivElement>) {
    const items = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('button:not(:disabled)'));
    moveOptionFocus(event, items, 'ArrowDown', 'ArrowUp');
  }

  function toggleCompactFocus() {
    setModeMenuOpen(false);
    props.onFocus();
    requestAnimationFrame(() => (props.focusMode ? moreTrigger : exitFocusButton).current?.focus({ preventScroll: true }));
  }

  const compactMenuItems: OverflowMenuEntry[] = props.compact ? [
    { key: 'previous', icon: 'chevron_left', label: 'Previous', disabled: !props.hasPrevious, title: props.previousTitle, onSelect: props.onPrevious },
    { key: 'next', icon: 'chevron_right', label: 'Next', disabled: !props.hasNext, title: props.nextTitle, onSelect: props.onNext },
    { key: 'find', icon: 'search', label: 'Find', title: findLabelWithKeys, onSelect: props.onFind },
    ...(props.onHeadings ? [{ key: 'headings', icon: 'format_list_bulleted', label: 'Headings…', onSelect: props.onHeadings }] : []),
    {
      key: 'commentary', icon: 'forum', label: 'Commentary', onSelect: props.onCommentary,
      trailing: props.commentaryCount ? <span className="editor-commentary-count">{props.commentaryCount}</span> : null,
    },
    { key: 'focus', icon: 'center_focus_strong', label: 'Focus', onSelect: toggleCompactFocus },
    { type: 'separator', key: 'compact-divider' },
  ] : [];
  const moreMenuItems: OverflowMenuEntry[] = [
    ...compactMenuItems,
    { key: 'merge', icon: 'merge_type', label: 'Merge', onSelect: props.onMerge, disabled: props.mergeDisabled, title: props.mergeTitle },
    { key: 'fork', icon: 'content_copy', label: props.forking ? 'Forking…' : 'Fork', onSelect: props.onFork, disabled: props.forkDisabled, title: props.forkTitle ?? 'Duplicate this note' },
    ...props.structureMenuItems,
    { key: 'ai-tools', icon: 'auto_awesome', label: 'AI Tools', onSelect: props.onAiTools, disabled: !!props.aiToolsDisabledReason, title: props.aiToolsDisabledReason },
    { type: 'separator', key: 'delete-divider' },
    { key: 'delete', icon: 'delete', label: 'Delete', onSelect: props.onDelete, danger: true },
  ];

  const saveButton = showSaveButton && (
    <button
      type="button"
      ref={saveButtonRef}
      className={`editor-save-btn${props.dirty ? ' is-dirty' : ''}`}
      onClick={() => {
        noteSaveButtonActivation();
        props.onSave();
      }}
      disabled={props.saving || !props.dirty}
      aria-label={props.compact ? (props.saving ? 'Saving…' : 'Save') : undefined}
      aria-busy={props.saving || undefined}
      title={props.saving && props.compact ? 'Saving…' : saveLabelWithKeys}
    >
      {props.compact
        ? <Icon name={props.saving ? 'progress_activity' : 'save'} size={20} fill={props.dirty && !props.saving} />
        : props.saving ? 'Saving…' : 'Save'}
    </button>
  );

  return (
    <header className={`editor-header${props.compact ? ' is-compact' : ''}`}>
      <div className="editor-header-main">
        <div className="editor-header-leading">
          <button type="button" className={`editor-header-back${showBackDestination ? ' editor-header-back--named' : ''}`} onClick={props.onBack} title={backLabel} aria-label={backLabel}>
            <Icon name="arrow_back" size={18} />{!props.compact && <span>{backLabel}</span>}
            {showBackDestination && <span className="editor-header-title-text">{backDestinationName}</span>}
          </button>
          {props.compact && !showBackDestination && props.compactTitle}
          {!props.compact && <div className="editor-header-neighbors">
            <button type="button" className="editor-header-icon" disabled={!props.hasPrevious} onClick={props.onPrevious} title={props.previousTitle ?? 'Previous note'} aria-label="Previous note"><Icon name="chevron_left" size={20} /></button>
            <button type="button" className="editor-header-icon" disabled={!props.hasNext} onClick={props.onNext} title={props.nextTitle ?? 'Next note'} aria-label="Next note"><Icon name="chevron_right" size={20} /></button>
          </div>}
          {!props.modeDisabled && (props.compact ? (
            <div className="editor-header-popover-root" ref={modeRoot}>
              <button
                type="button"
                ref={modeTrigger}
                className="editor-header-mode-trigger"
                aria-label={`Note mode: ${MODE_LABELS[props.mode]}`}
                aria-haspopup="menu"
                aria-expanded={showingModeMenu}
                aria-controls={showingModeMenu ? modeMenuId : undefined}
                onClick={() => setModeMenuOpen((current) => !current)}
              >
                {MODE_LABELS[props.mode]}<Icon name="expand_more" size={18} />
              </button>
              {showingModeMenu && (
                <div
                  id={modeMenuId}
                  className="editor-header-popover editor-header-mode-menu"
                  role="menu"
                  aria-label="Note mode"
                  onKeyDown={handleModeMenuKeyDown}
                  onBlur={(event) => {
                    if (!modeRoot.current?.contains(event.relatedTarget)) setModeMenuOpen(false);
                  }}
                >
                  {MODES.map((candidate) => (
                    <button
                      key={candidate}
                      type="button"
                      role="menuitemradio"
                      tabIndex={-1}
                      aria-checked={candidate === props.mode}
                      onClick={() => {
                        setModeMenuOpen(false);
                        modeTrigger.current?.focus({ preventScroll: true });
                        props.onModeChange(candidate);
                      }}
                    >
                      <span>{MODE_LABELS[candidate]}</span>
                      {candidate === props.mode && <Icon name="check" size={18} />}
                    </button>
                  ))}
                </div>
              )}
            </div>
          ) : (
            <div
              className="editor-mode-switcher"
              role="tablist"
              aria-label="Note mode"
              onKeyDown={(event) => {
                const tabs = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('button'));
                moveOptionFocus(event, tabs, 'ArrowRight', 'ArrowLeft');
              }}
            >
              {MODES.map((candidate) => (
                <button
                  key={candidate}
                  type="button"
                  role="tab"
                  aria-selected={candidate === props.mode}
                  tabIndex={candidate === props.mode ? 0 : -1}
                  onClick={() => props.onModeChange(candidate)}
                >
                  {MODE_LABELS[candidate]}
                </button>
              ))}
            </div>
          ))}
        </div>
        <div className="editor-header-actions">
          {!props.compact && <>
            <button type="button" className="editor-header-icon" onClick={props.onFind} aria-pressed={props.findOpen ?? false} title={findLabelWithKeys} aria-label="Find in note"><Icon name="search" size={18} /></button>
            <CommentaryButton count={props.commentaryCount} open={props.commentaryOpen ?? false} onClick={props.onCommentary} />
            <button type="button" className="editor-header-focus" onClick={props.onFocus} aria-pressed={props.focusMode} aria-label={props.focusMode ? 'Exit focus mode' : 'Focus mode'} title={props.focusMode ? 'Exit focus mode' : 'Focus mode'}><Icon name={props.focusMode ? 'close_fullscreen' : 'center_focus_strong'} size={18} /><span>Focus</span></button>
          </>}
          <SaveStatus
            state={resolveSaveStatusState({ saving: props.saving, saveFailed, dirty: props.dirty })}
            failureMessage={props.saveFailureMessage}
            failureDescriptionId={props.saveFailureDescriptionId}
            compact={props.compact}
          />
          {saveButton}
          {props.compact && props.focusMode && <button type="button" className="editor-header-focus" ref={exitFocusButton} onClick={toggleCompactFocus} title="Exit focus mode" aria-label="Exit focus mode"><Icon name="close_fullscreen" size={18} /></button>}
          {(!props.compact || !props.focusMode) && <OverflowMenu
            className="editor-header-popover-root"
            items={moreMenuItems}
            triggerRef={moreTrigger}
            triggerClassName="editor-header-icon editor-header-more-trigger"
            triggerAriaLabel="More editor actions"
            triggerTitle="More"
            triggerContent={<><Icon name="more_vert" size={20} />{!props.compact && <span>More</span>}</>}
            menuAriaLabel="Editor actions"
            menuClassName="editor-header-more-menu"
          />}
        </div>
      </div>
      {props.compact && compactDetails && (
        // Row two: the editing tools people reach for while writing, then Details, which opens the
        // full title, status, due date, classification, book position and the rest.
        <div className="editor-header-action-row">
          {props.attachCompactToolsHost
            ? <div className="editor-compact-tools" ref={props.attachCompactToolsHost} />
            : <span className="editor-compact-tools-spacer" />}
          <span className="editor-header-action-rule" aria-hidden="true" />
          <button
            type="button"
            ref={compactDetails.toggleRef}
            className="editor-header-details-toggle"
            aria-expanded={compactDetails.open}
            aria-controls={compactDetails.id}
            onClick={compactDetails.onToggle}
          >
            Details
            <Icon name={compactDetails.open ? 'expand_less' : 'expand_more'} size={18} />
          </button>
        </div>
      )}
    </header>
  );
}

function moveOptionFocus(
  event: ReactKeyboardEvent<HTMLDivElement>,
  options: HTMLButtonElement[],
  forwardKey: string,
  backKey: string,
) {
  const index = options.findIndex((option) => option === document.activeElement);
  if (index === -1) return;
  let next: number;
  if (event.key === forwardKey) next = (index + 1) % options.length;
  else if (event.key === backKey) next = (index + options.length - 1) % options.length;
  else if (event.key === 'Home') next = 0;
  else if (event.key === 'End') next = options.length - 1;
  else return;
  event.preventDefault();
  options[next].focus();
}

function CommentaryButton({ count, open, onClick }: { count: number; open: boolean; onClick: () => void }) {
  return <button type="button" className="editor-header-icon editor-commentary-btn" onClick={onClick} aria-pressed={open} title="Open commentary" aria-label={count ? `Open commentary, ${count} items` : 'Open commentary'}>
    <Icon name="forum" size={18} />{count > 0 && <span className="editor-commentary-count">{count}</span>}
  </button>;
}
