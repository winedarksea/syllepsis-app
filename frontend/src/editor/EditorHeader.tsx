import { useEffect, useId, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type ReactNode, type RefObject } from 'react';
import { Icon } from '../components/Icon';
import type { NoteScreenMode } from '../types';
import type { RegisterMenuDismissal } from './useNoteBackNavigation';
import './EditorHeader.css';

export interface EditorHeaderProps {
  compact: boolean;
  compactTitle?: ReactNode;
  compactDetails?: { id: string; open: boolean; onToggle: () => void };
  registerMenuDismissal?: RegisterMenuDismissal;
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
  onFind: () => void;
  onCommentary: () => void;
  commentaryCount: number;
  onFocus: () => void;
  focusMode: boolean;
  dirty: boolean;
  saving: boolean;
  onSave: () => void;
  onMerge: () => void;
  mergeDisabled: boolean;
  mergeTitle: string;
  onFork: () => void;
  forkDisabled: boolean;
  forkTitle?: string;
  forking: boolean;
  onSplit: () => void;
  splitDisabled: boolean;
  splitTitle: string;
  onAiTools: () => void;
  aiToolsDisabledReason?: string;
  onDelete: () => void;
}

const MODE_LABELS = { read: 'Read', edit: 'Edit', source: 'Source' } as const;
const MODES: NoteScreenMode[] = ['read', 'edit', 'source'];
type OpenMenu = 'mode' | 'more';

export function EditorHeader(props: EditorHeaderProps) {
  const { registerMenuDismissal, compactDetails } = props;
  const [openMenu, setOpenMenu] = useState<OpenMenu | null>(null);
  const modeMenuId = useId();
  const moreMenuId = useId();
  const modeRoot = useRef<HTMLDivElement>(null);
  const moreRoot = useRef<HTMLDivElement>(null);
  const modeTrigger = useRef<HTMLButtonElement>(null);
  const localMoreTrigger = useRef<HTMLButtonElement>(null);
  const moreTrigger = props.moreButtonRef ?? localMoreTrigger;
  const exitFocusButton = useRef<HTMLButtonElement>(null);

  const showingModeMenu = openMenu === 'mode' && props.compact && !props.modeDisabled;
  const showingMoreMenu = openMenu === 'more' && (!props.compact || !props.focusMode);

  useEffect(() => {
    if (!showingModeMenu && !showingMoreMenu) return;

    const root = showingModeMenu ? modeRoot.current : moreRoot.current;
    const trigger = showingModeMenu ? modeTrigger.current : moreTrigger.current;
    const initialItem = showingModeMenu ? '[aria-checked="true"]' : '[role="menuitem"]:not(:disabled)';
    root?.querySelector<HTMLButtonElement>(initialItem)?.focus({ preventScroll: true });

    function dismissFromOutside(event: PointerEvent) {
      if (event.target instanceof Node && !root?.contains(event.target)) setOpenMenu(null);
    }

    function dismissAndRestoreFocus() {
      setOpenMenu(null);
      trigger?.focus({ preventScroll: true });
    }

    function dismissWithEscape(event: KeyboardEvent) {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      event.preventDefault();
      dismissAndRestoreFocus();
    }

    const unregisterMenuDismissal = registerMenuDismissal?.(dismissAndRestoreFocus);
    document.addEventListener('pointerdown', dismissFromOutside);
    document.addEventListener('keydown', dismissWithEscape);
    return () => {
      unregisterMenuDismissal?.();
      document.removeEventListener('pointerdown', dismissFromOutside);
      document.removeEventListener('keydown', dismissWithEscape);
    };
  }, [moreTrigger, registerMenuDismissal, showingModeMenu, showingMoreMenu]);

  function toggleMenu(menu: OpenMenu) {
    setOpenMenu((current) => current === menu ? null : menu);
  }

  function handleMenuKeyDown(event: ReactKeyboardEvent<HTMLDivElement>) {
    const items = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('button:not(:disabled)'));
    moveOptionFocus(event, items, 'ArrowDown', 'ArrowUp');
  }

  function runMenuAction(action: () => void) {
    setOpenMenu(null);
    moreTrigger.current?.focus({ preventScroll: true });
    action();
  }

  function toggleCompactFocus() {
    setOpenMenu(null);
    props.onFocus();
    requestAnimationFrame(() => (props.focusMode ? moreTrigger : exitFocusButton).current?.focus({ preventScroll: true }));
  }

  const saveButton = (
    <button
      type="button"
      className={`editor-save-btn${props.dirty ? ' is-dirty' : ''}`}
      onClick={props.onSave}
      disabled={props.saving || !props.dirty}
      aria-label={props.compact ? (props.saving ? 'Saving…' : 'Save') : undefined}
      aria-busy={props.saving || undefined}
      title={props.saving && props.compact ? 'Saving…' : props.dirty ? 'Unsaved changes' : undefined}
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
          <button type="button" className="editor-header-back" onClick={props.onBack} title="Back" aria-label="Back">
            <Icon name="arrow_back" size={18} />{!props.compact && <span>Back</span>}
          </button>
          {props.compact && props.compactTitle}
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
                onClick={() => toggleMenu('mode')}
              >
                {MODE_LABELS[props.mode]}<Icon name="expand_more" size={18} />
              </button>
              {showingModeMenu && (
                <div
                  id={modeMenuId}
                  className="editor-header-popover editor-header-mode-menu"
                  role="menu"
                  aria-label="Note mode"
                  onKeyDown={handleMenuKeyDown}
                  onBlur={(event) => {
                    if (!modeRoot.current?.contains(event.relatedTarget)) setOpenMenu(null);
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
                        setOpenMenu(null);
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
            <button type="button" className="editor-header-icon" onClick={props.onFind} title="Find in note" aria-label="Find in note"><Icon name="search" size={18} /></button>
            <CommentaryButton count={props.commentaryCount} onClick={props.onCommentary} />
            <button type="button" className="editor-header-focus" onClick={props.onFocus} aria-pressed={props.focusMode} aria-label={props.focusMode ? 'Exit focus mode' : 'Focus mode'} title={props.focusMode ? 'Exit focus mode' : 'Focus mode'}><Icon name={props.focusMode ? 'close_fullscreen' : 'center_focus_strong'} size={18} /><span>Focus</span></button>
          </>}
          {saveButton}
          {props.compact && props.focusMode && <button type="button" className="editor-header-focus" ref={exitFocusButton} onClick={toggleCompactFocus} title="Exit focus mode" aria-label="Exit focus mode"><Icon name="close_fullscreen" size={18} /></button>}
          {(!props.compact || !props.focusMode) && <div className="editor-header-popover-root" ref={moreRoot}>
            <button type="button" ref={moreTrigger} className="editor-header-icon editor-header-more-trigger" onClick={() => toggleMenu('more')} aria-haspopup="menu" aria-expanded={showingMoreMenu} aria-controls={showingMoreMenu ? moreMenuId : undefined} aria-label="More editor actions" title="More"><Icon name="more_vert" size={20} />{!props.compact && <span>More</span>}</button>
            {showingMoreMenu && <div
              id={moreMenuId}
              className="editor-header-popover editor-header-more-menu"
              role="menu"
              aria-label="Editor actions"
              onKeyDown={handleMenuKeyDown}
              onBlur={(event) => {
                if (!moreRoot.current?.contains(event.relatedTarget)) setOpenMenu(null);
              }}
            >
              {props.compact && <>
                {compactDetails && <MenuAction
                  icon="info"
                  label={compactDetails.open ? 'Hide details' : 'Details'}
                  controls={compactDetails.id}
                  expanded={compactDetails.open}
                  onClick={() => runMenuAction(compactDetails.onToggle)}
                />}
                <MenuAction icon="chevron_left" label="Previous" disabled={!props.hasPrevious} title={props.previousTitle} onClick={() => runMenuAction(props.onPrevious)} />
                <MenuAction icon="chevron_right" label="Next" disabled={!props.hasNext} title={props.nextTitle} onClick={() => runMenuAction(props.onNext)} />
                <MenuAction icon="search" label="Find" onClick={() => runMenuAction(props.onFind)} />
                <MenuAction icon="forum" label="Commentary" onClick={() => runMenuAction(props.onCommentary)} count={props.commentaryCount} />
                <MenuAction icon="center_focus_strong" label="Focus" onClick={toggleCompactFocus} />
                <div className="editor-header-menu-divider" />
              </>}
              <MenuAction icon="merge_type" label="Merge" onClick={() => runMenuAction(props.onMerge)} disabled={props.mergeDisabled} title={props.mergeTitle} />
              <MenuAction icon="content_copy" label={props.forking ? 'Forking…' : 'Fork'} onClick={() => runMenuAction(props.onFork)} disabled={props.forkDisabled} title={props.forkTitle ?? 'Duplicate this note'} />
              <MenuAction icon="call_split" label="Split" onClick={() => runMenuAction(props.onSplit)} disabled={props.splitDisabled} title={props.splitTitle} />
              <MenuAction icon="auto_awesome" label="AI Tools" onClick={() => runMenuAction(props.onAiTools)} disabled={!!props.aiToolsDisabledReason} title={props.aiToolsDisabledReason} />
              <div className="editor-header-menu-divider" />
              <MenuAction icon="delete" label="Delete" onClick={() => runMenuAction(props.onDelete)} danger />
            </div>}
          </div>}
        </div>
      </div>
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

function CommentaryButton({ count, onClick }: { count: number; onClick: () => void }) {
  return <button type="button" className="editor-header-icon editor-commentary-btn" onClick={onClick} title="Open commentary" aria-label={count ? `Open commentary, ${count} items` : 'Open commentary'}>
    <Icon name="forum" size={18} />{count > 0 && <span className="editor-commentary-count">{count}</span>}
  </button>;
}

function MenuAction({ icon, label, onClick, disabled = false, title, danger = false, count, controls, expanded }: {
  icon: string; label: string; onClick: () => void; disabled?: boolean; title?: string; danger?: boolean; count?: number;
  controls?: string; expanded?: boolean;
}) {
  return <button type="button" role="menuitem" tabIndex={-1} className={`editor-header-menu-item${danger ? ' is-danger' : ''}`} onClick={onClick} disabled={disabled} title={title} aria-controls={controls} aria-expanded={expanded}>
    <Icon name={icon} size={18} /><span>{label}</span>{count ? <span className="editor-commentary-count">{count}</span> : null}
  </button>;
}
