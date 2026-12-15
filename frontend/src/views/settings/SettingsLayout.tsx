import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Icon } from '../../components/Icon';
import { clearRequestedSettingsSection, requestedSettingsSectionId } from '../../lib/settingsSectionRequest';
import './SettingsLayout.css';

export interface SettingsSection {
  id: string;
  title: string;
  summary: string;
  content: ReactNode;
}

interface SettingsLayoutProps {
  bookSections: SettingsSection[];
  deviceSections: SettingsSection[];
  defaultSectionId: string;
}

export function SettingsLayout({ bookSections, deviceSections, defaultSectionId }: SettingsLayoutProps) {
  const [openSectionId, setOpenSectionId] = useState<string | null>(requestedSettingsSectionId);
  const [visitedSectionIds, setVisitedSectionIds] = useState<ReadonlySet<string>>(() => new Set());
  const [showMenu, setShowMenu] = useState(() => requestedSettingsSectionId() === null);
  const menu = useRef<HTMLElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const menuScrollPosition = useRef(0);
  const focusTarget = useRef<'menu' | 'section' | null>(showMenu ? null : 'section');
  const layoutId = useId();
  const sections = [...bookSections, ...deviceSections];
  const currentSection = sections.find((section) => section.id === openSectionId) ??
    sections.find((section) => section.id === defaultSectionId) ?? sections[0];

  // Cleared after mount, not while reading: Strict Mode runs the state initialisers twice.
  useEffect(clearRequestedSettingsSection, []);

  useLayoutEffect(() => {
    if (focusTarget.current === 'section') {
      if (panel.current) panel.current.scrollTop = 0;
      document.getElementById(`${layoutId}-${currentSection.id}-heading`)?.focus({ preventScroll: true });
    } else if (focusTarget.current === 'menu') {
      if (menu.current) menu.current.scrollTop = menuScrollPosition.current;
      menu.current?.querySelector<HTMLButtonElement>('[aria-current="page"]')?.focus({ preventScroll: true });
    }
    focusTarget.current = null;
  }, [layoutId, openSectionId, currentSection.id, showMenu]);

  function openSection(sectionId: string) {
    if (!showMenu && sectionId === openSectionId) return;
    if (menu.current) menuScrollPosition.current = menu.current.scrollTop;
    focusTarget.current = 'section';
    setVisitedSectionIds((visited) => new Set([...visited, currentSection.id, sectionId]));
    setOpenSectionId(sectionId);
    setShowMenu(false);
  }

  function returnToMenu() {
    focusTarget.current = 'menu';
    setShowMenu(true);
  }

  function renderMenuGroup(title: string, group: SettingsSection[]) {
    if (group.length === 0) return null;
    return (
      <div className="sv-menu-group">
        <h3 className="sv-menu-title">{title}</h3>
        <ul>
          {group.map(({ id, title: sectionTitle, summary }) => (
            <li key={id}>
              <button
                type="button"
                className="sv-menu-item"
                aria-current={id === currentSection.id ? 'page' : undefined}
                onClick={() => openSection(id)}
              >
                <span>
                  <span className="sv-menu-item-title">{sectionTitle}</span>
                  <span className="sv-menu-item-summary">{summary}</span>
                </span>
                <Icon name="chevron_right" size={18} />
              </button>
            </li>
          ))}
        </ul>
      </div>
    );
  }

  return (
    <div className="sv-layout" data-show-menu={showMenu}>
      <nav className="sv-menu" ref={menu} aria-label="Settings sections">
        {renderMenuGroup('This book', bookSections)}
        {renderMenuGroup('This device', deviceSections)}
      </nav>
      <div className="sv-panel">
        <button type="button" className="sv-menu-back" onClick={returnToMenu}>
          <Icon name="chevron_left" size={20} />
          All settings
        </button>
        <div className="sv-scroll" ref={panel}>
          {/* Keep visited forms mounted so navigating between sections preserves their drafts. */}
          {sections.filter(({ id }) => id === currentSection.id || visitedSectionIds.has(id)).map(({ id, title, content }) => (
            <section className="sv-section" key={id} hidden={id !== currentSection.id}>
              <h3 className="sv-section-title" id={`${layoutId}-${id}-heading`} tabIndex={-1}>{title}</h3>
              <div className="sv-section-body">{content}</div>
            </section>
          ))}
        </div>
      </div>
    </div>
  );
}
