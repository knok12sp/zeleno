import { useDeferredValue, useMemo, useState, type ReactNode } from 'react';
import { errorMessage, openFolder, openModPage } from '../lib/api';
import { formatNumber } from '../lib/format';
import type { EnvironmentInfo, ToastTone } from '../types';
import { ExternalIcon, FolderIcon, RefreshIcon, SearchIcon, XIcon } from './icons';

const MAX_ROWS = 200;

interface ModsViewProps {
  env: EnvironmentInfo | null;
  envLoading: boolean;
  onRescan: () => void;
  rescanning: boolean;
  notify: (tone: ToastTone, message: string, detail?: string) => void;
}

const fold = (value: string) =>
  value.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();

export function ModsView({ env, envLoading, onRescan, rescanning, notify }: ModsViewProps) {
  const [text, setText] = useState('');
  const query = useDeferredValue(text);

  const installed = useMemo(() => env?.installedMods ?? [], [env]);
  const matches = useMemo(() => {
    const tokens = fold(query).split(/\s+/).filter(Boolean);
    if (tokens.length === 0) return installed;
    return installed.filter((mod) => {
      const hay = fold(`${mod.name ?? ''} ${mod.id}`);
      return tokens.every((token) => hay.includes(token));
    });
  }, [installed, query]);

  const shown = matches.slice(0, MAX_ROWS);
  const workshopDir = env?.workshopDir ?? null;

  function openFolderHere() {
    void openFolder('workshop').catch((error) => {
      notify('error', 'Could not open the Workshop folder', errorMessage(error));
    });
  }

  function openWorkshopPage(id: number, name: string | null) {
    void openModPage(id).catch((error) => {
      notify(
        'error',
        `Could not open ${name ?? `Workshop item ${id}`} in Steam`,
        errorMessage(error),
      );
    });
  }

  let subtitle: string;
  if (!env) {
    subtitle = envLoading ? 'Checking Workshop content…' : 'Workshop content unavailable.';
  } else {
    subtitle = `${formatNumber(installed.length)} ${
      installed.length === 1 ? 'mod installed' : 'mods installed'
    } · DayZ Workshop content`;
  }

  let body: ReactNode;
  if (!env) {
    body = (
      <div className="state" role="status">
        {envLoading ? (
          <>
            <span className="spinner" aria-hidden="true" />
            <h2>Checking Workshop content</h2>
            <p>Looking for installed DayZ mods in your Steam libraries.</p>
          </>
        ) : (
          <>
            <h2>Couldn’t check your Workshop content</h2>
            <p>Press Re-scan to try again.</p>
          </>
        )}
      </div>
    );
  } else if (installed.length === 0) {
    body = (
      <div className="state">
        <h2>No DayZ mods found</h2>
        <p>
          Zeleno found no subscribed Workshop mods for DayZ (app 221100). Open a server’s missing
          mods in Steam to subscribe. Steam downloads them; then press Re-scan.
        </p>
        <p className="state__hint">
          {workshopDir
            ? `Looking in ${workshopDir}`
            : 'No Workshop folder exists yet. Steam creates it after the first DayZ mod is subscribed.'}
        </p>
        {!workshopDir && (
          <button type="button" className="btn btn--primary" onClick={onRescan} disabled={rescanning}>
            <RefreshIcon size={15} />
            Re-scan
          </button>
        )}
      </div>
    );
  } else if (matches.length === 0) {
    body = (
      <div className="state">
        <h2>No mods match “{text.trim()}”</h2>
        <p>Try part of a mod name or a Workshop ID.</p>
        <button type="button" className="btn btn--primary" onClick={() => setText('')}>
          Clear search
        </button>
      </div>
    );
  } else {
    body = (
      <div className="card mods-card">
        <ul className="installed-list" aria-label="Installed DayZ Workshop mods">
          {shown.map((mod) => {
            const label = mod.name ?? `Workshop item ${mod.id}`;
            return (
              <li key={mod.id} className="installed-row">
                <div className="installed-row__text">
                  <span className="installed-row__name" title={mod.name ?? undefined}>
                    {mod.name ?? 'Unnamed mod'}
                  </span>
                  <span className="installed-row__meta">
                    <span className="mono">ID {mod.id}</span>
                    <span className="installed-row__sep" aria-hidden="true">
                      ·
                    </span>
                    <span className="installed-row__path mono" title={mod.path}>
                      {mod.path}
                    </span>
                  </span>
                </div>
                <button
                  type="button"
                  className="icon-btn"
                  onClick={() => openWorkshopPage(mod.id, mod.name)}
                  aria-label={`Open ${label} in Steam Workshop`}
                  title="Open in Steam Workshop"
                >
                  <ExternalIcon size={16} />
                </button>
              </li>
            );
          })}
        </ul>
        {matches.length > MAX_ROWS && (
          <p className="mods-card__note">
            Showing the first {formatNumber(MAX_ROWS)} of {formatNumber(matches.length)} matches.
            Search to narrow the list.
          </p>
        )}
      </div>
    );
  }

  return (
    <div className="view view--narrow">
      <div className="page-head">
        <div className="page-head__text">
          <h1 className="page-title">Mods</h1>
          <p className="page-sub">{subtitle}</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn--ghost" onClick={onRescan} disabled={rescanning}>
            <RefreshIcon size={15} />
            {rescanning ? 'Scanning…' : 'Re-scan'}
          </button>
          <button
            type="button"
            className="btn btn--ghost"
            onClick={openFolderHere}
            disabled={!workshopDir}
          >
            <FolderIcon size={15} />
            Open folder
          </button>
        </div>
      </div>

      <div className="controls controls--single">
        <div className="search">
          <SearchIcon size={17} className="search__icon" />
          <label className="sr-only" htmlFor="mod-search">
            Search installed mods
          </label>
          <input
            id="mod-search"
            className="search__input"
            type="search"
            value={text}
            placeholder="Search name or Workshop ID"
            autoComplete="off"
            spellCheck={false}
            onChange={(event) => setText(event.target.value)}
          />
          {text !== '' && (
            <button
              type="button"
              className="icon-btn icon-btn--small search__clear"
              aria-label="Clear search"
              onClick={() => setText('')}
            >
              <XIcon size={15} />
            </button>
          )}
        </div>
      </div>

      {body}
    </div>
  );
}
