import type { EnvironmentInfo, View } from '../types';

interface TopBarProps {
  view: View;
  onNavigate: (view: View) => void;
  env: EnvironmentInfo | null;
  envLoading: boolean;
  favoriteCount: number;
}

const NAV: { id: View; label: string }[] = [
  { id: 'servers', label: 'Servers' },
  { id: 'favorites', label: 'Favorites' },
  { id: 'mods', label: 'Mods' },
  { id: 'settings', label: 'Settings' },
];

function setupStatus(env: EnvironmentInfo | null, envLoading: boolean) {
  if (envLoading) return { tone: 'idle', label: 'Checking setup…' };
  if (!env) return { tone: 'error', label: 'Setup check failed' };
  if (!env.dayzDir) return { tone: 'error', label: 'DayZ not found' };
  if (env.launcher === 'none') return { tone: 'error', label: 'Steam not found' };
  return { tone: 'ok', label: 'Ready to launch' };
}

export function TopBar({ view, onNavigate, env, envLoading, favoriteCount }: TopBarProps) {
  const status = setupStatus(env, envLoading);

  return (
    <header className="topbar">
      <div className="topbar__brand">
        <button
          type="button"
          className="brand"
          onClick={() => onNavigate('servers')}
          aria-label="Zeleno, go to Servers"
        >
          <span className="brand__mark" aria-hidden="true">
            Z
          </span>
          <span className="brand__name">Zeleno</span>
        </button>
      </div>

      <nav className="topbar__nav" aria-label="Primary">
        <div className="tabs">
          {NAV.map((item) => {
            const active = view === item.id;
            return (
              <button
                key={item.id}
                type="button"
                className="tabs__tab"
                aria-current={active ? 'page' : undefined}
                onClick={() => onNavigate(item.id)}
              >
                {item.label}
                {item.id === 'favorites' && favoriteCount > 0 && (
                  <span className="tabs__count">{favoriteCount}</span>
                )}
              </button>
            );
          })}
        </div>
      </nav>

      <div className="topbar__status">
        <button
          type="button"
          className={`status status--${status.tone}`}
          onClick={() => onNavigate('settings')}
          aria-label={`${status.label}. Open setup settings.`}
          title="Open setup settings"
        >
          <span className="status__dot" aria-hidden="true" />
          <span className="status__label">{status.label}</span>
        </button>
      </div>
    </header>
  );
}
