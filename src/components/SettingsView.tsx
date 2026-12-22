import { useEffect, useState, type FormEvent } from 'react';
import { errorMessage, openFolder } from '../lib/api';
import type { EnvironmentInfo, FolderKind, LauncherKind, Settings, ToastTone } from '../types';
import { AlertIcon, FolderIcon, RefreshIcon } from './icons';

interface SettingsViewProps {
  settings: Settings | null;
  env: EnvironmentInfo | null;
  envLoading: boolean;
  rescanning: boolean;
  onRescan: () => void;
  onSave: (next: Settings) => Promise<Settings>;
  notify: (tone: ToastTone, message: string, detail?: string) => void;
}

const FOLDER_BUTTONS: { kind: FolderKind; label: string; fromEnv?: 'dayzDir' | 'workshopDir' }[] = [
  { kind: 'dayz', label: 'DayZ folder', fromEnv: 'dayzDir' },
  { kind: 'workshop', label: 'Workshop folder', fromEnv: 'workshopDir' },
  { kind: 'config', label: 'Config folder' },
  { kind: 'cache', label: 'Cache folder' },
];

const DIAG_STATUS: Record<string, string> = { ok: 'OK', warn: 'Warning', error: 'Error' };

export function SettingsView({
  settings,
  env,
  envLoading,
  rescanning,
  onRescan,
  onSave,
  notify,
}: SettingsViewProps) {
  const [draft, setDraft] = useState<Settings | null>(settings);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  if (!draft || !settings) {
    return (
      <div className="view view--narrow">
        <div className="page-head">
          <div className="page-head__text">
            <h1 className="page-title">Settings</h1>
          </div>
        </div>
        <div className="state" role="status">
          <span className="spinner" aria-hidden="true" />
          <h2>Loading settings</h2>
          <p>Reading your saved launcher preferences.</p>
        </div>
      </div>
    );
  }

  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);

  function update(patch: Partial<Settings>) {
    setDraft((prev) => (prev ? { ...prev, ...patch } : prev));
  }

  function open(kind: FolderKind) {
    void openFolder(kind).catch((err) => {
      notify('error', 'Could not open the folder', errorMessage(err));
    });
  }

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!dirty || saving || !draft) return;
    setSaving(true);
    setError(null);
    try {
      const saved = await onSave(draft);
      setDraft(saved);
      notify('ok', 'Settings saved.');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  }

  const kv: { label: string; value: string | null; fallback: string }[] = env
    ? [
        { label: 'DayZ folder', value: env.dayzDir, fallback: 'Not found' },
        { label: 'Workshop folder', value: env.workshopDir, fallback: 'Not found' },
        {
          label: 'Steam launcher',
          value:
            env.launcher === 'none'
              ? null
              : `${env.launcher === 'flatpak' ? 'Flatpak' : 'Native'}${env.steamBinary ? ` at ${env.steamBinary}` : ''}`,
          fallback: 'Not found',
        },
        {
          label: 'Proton versions',
          value: env.protonVersions.length > 0 ? env.protonVersions.join(', ') : null,
          fallback: 'None detected',
        },
        { label: 'Settings file', value: env.configPath, fallback: 'Unavailable' },
        { label: 'Server cache', value: env.cachePath, fallback: 'Unavailable' },
      ]
    : [];

  return (
    <div className="view view--narrow">
      <div className="page-head">
        <div className="page-head__text">
          <h1 className="page-title">Settings</h1>
          <p className="page-sub">
            Saved on this computer only{env ? ` · ${env.configPath}` : ''}
          </p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn--ghost" onClick={onRescan} disabled={rescanning}>
            <RefreshIcon size={15} />
            {rescanning ? 'Scanning…' : 'Re-scan setup'}
          </button>
        </div>
      </div>

      <form className="settings" onSubmit={handleSubmit} noValidate>
        <div className="settings__body">
          {error && (
            <div className="form-error" role="alert">
              <AlertIcon size={16} />
              <p>{error}</p>
            </div>
          )}

          <section className="card form-section" aria-labelledby="settings-launch">
            <h2 id="settings-launch" className="section-title">
              Launch
            </h2>
            <p className="form-section__desc">How Zeleno asks Steam to start DayZ.</p>

            <div className="form-grid">
              <div className="field">
                <label htmlFor="profile-name">Profile name</label>
                <input
                  id="profile-name"
                  type="text"
                  value={draft.profileName}
                  maxLength={32}
                  autoComplete="off"
                  spellCheck={false}
                  aria-describedby="profile-name-hint"
                  onChange={(event) => update({ profileName: event.target.value })}
                />
                <p id="profile-name-hint" className="field__hint">
                  Passed to DayZ as <code>-name</code>. Letters, numbers, spaces, dots, dashes and
                  underscores, up to 32 characters. Leave empty for the default profile.
                </p>
              </div>

              <div className="field">
                <label htmlFor="launcher">Steam launcher</label>
                <select
                  id="launcher"
                  value={draft.launcher}
                  aria-describedby="launcher-hint"
                  onChange={(event) => update({ launcher: event.target.value as LauncherKind })}
                >
                  <option value="auto">Auto-detect (recommended)</option>
                  <option value="native">Native Steam</option>
                  <option value="flatpak">Flatpak Steam</option>
                </select>
                <p id="launcher-hint" className="field__hint">
                  Auto uses native Steam when it is installed and falls back to Flatpak.
                </p>
              </div>
            </div>

            <fieldset className="field fieldset">
              <legend>Launch flags</legend>
              <div className="check-group">
                <label className="check">
                  <input
                    type="checkbox"
                    checked={draft.launchFlags.noSplash}
                    onChange={(event) =>
                      update({
                        launchFlags: { ...draft.launchFlags, noSplash: event.target.checked },
                      })
                    }
                  />
                  <span className="check__text">
                    <span>Skip the Bohemia splash screen</span>
                    <code>-nosplash</code>
                  </span>
                </label>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={draft.launchFlags.noPause}
                    onChange={(event) =>
                      update({
                        launchFlags: { ...draft.launchFlags, noPause: event.target.checked },
                      })
                    }
                  />
                  <span className="check__text">
                    <span>Keep DayZ running when the window loses focus</span>
                    <code>-noPause</code>
                  </span>
                </label>
              </div>
            </fieldset>

            <div className="field">
              <label htmlFor="extra-args">Extra launch arguments</label>
              <input
                id="extra-args"
                className="input--mono"
                type="text"
                value={draft.extraArgs}
                placeholder="-window"
                autoComplete="off"
                spellCheck={false}
                aria-describedby="extra-args-hint"
                onChange={(event) => update({ extraArgs: event.target.value })}
              />
              <p id="extra-args-hint" className="field__hint">
                Optional arguments appended to the launch command. Double quotes group words.
                Nothing is run through a shell.
              </p>
            </div>
          </section>

          <section className="card form-section" aria-labelledby="settings-steam">
            <h2 id="settings-steam" className="section-title">
              Steam folders
            </h2>
            <p className="form-section__desc">
              Zeleno searches the standard native, Flatpak and Snap locations. Point it at a
              specific library here if DayZ lives somewhere else.
            </p>

            <div className="field">
              <label htmlFor="steam-root">Steam folder override</label>
              <input
                id="steam-root"
                className="input--mono"
                type="text"
                value={draft.steamRoot ?? ''}
                placeholder="Detected automatically"
                autoComplete="off"
                spellCheck={false}
                aria-describedby="steam-root-hint"
                onChange={(event) =>
                  update({ steamRoot: event.target.value === '' ? null : event.target.value })
                }
              />
              <p id="steam-root-hint" className="field__hint">
                Absolute path to a Steam library root, the folder that contains{' '}
                <code>steamapps</code>. Leave empty for automatic detection.
              </p>
            </div>

            <div className="field">
              <h3 className="sub-title">Detected libraries</h3>
              {env && env.libraries.length > 0 ? (
                <ul className="paths">
                  {env.libraries.map((library) => (
                    <li key={library.path}>
                      <span className="paths__path mono">{library.path}</span>
                      <span
                        className={`paths__note${library.dayzDir ? ' paths__note--found' : ''}`}
                      >
                        {library.dayzDir ? 'DayZ installed here' : 'No DayZ here'}
                      </span>
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="muted">
                  {env
                    ? 'No Steam libraries found. Set a Steam folder override above and save.'
                    : envLoading
                      ? 'Scanning Steam libraries…'
                      : 'Steam libraries could not be checked. Press Re-scan setup.'}
                </p>
              )}
            </div>
          </section>

          <section className="card form-section" aria-labelledby="settings-environment">
            <h2 id="settings-environment" className="section-title">
              Environment
            </h2>
            <p className="form-section__desc">
              What Zeleno found on this machine. Values update when you save settings or press
              Re-scan setup.
            </p>

            {env ? (
              <>
                <dl className="kv">
                  {kv.map((row) => (
                    <div key={row.label} className="kv__row">
                      <dt>{row.label}</dt>
                      <dd className={row.value ? 'mono' : 'kv__missing'}>
                        {row.value ?? row.fallback}
                      </dd>
                    </div>
                  ))}
                </dl>

                <div className="btn-row" role="group" aria-label="Open folders">
                  {FOLDER_BUTTONS.map(({ kind, label, fromEnv }) => (
                    <button
                      key={kind}
                      type="button"
                      className="btn btn--ghost btn--small"
                      onClick={() => open(kind)}
                      disabled={fromEnv ? !env[fromEnv] : false}
                    >
                      <FolderIcon size={14} />
                      {label}
                    </button>
                  ))}
                </div>

                <ul className="diag" aria-label="Setup diagnostics">
                  {env.diagnostics.map((item, index) => (
                    <li
                      key={`${item.label}-${index}`}
                      className={`diag__item diag__item--${item.status}`}
                    >
                      <span className={`status-dot status-dot--${item.status}`} aria-hidden="true" />
                      <span className="diag__label">{item.label}</span>
                      <span className={`diag__state diag__state--${item.status}`}>
                        {DIAG_STATUS[item.status] ?? item.status}
                      </span>
                      <span className="diag__detail">{item.detail}</span>
                    </li>
                  ))}
                </ul>
              </>
            ) : (
              <p className="muted">
                {envLoading
                  ? 'Scanning your Steam setup…'
                  : 'Your Steam setup could not be checked. Press Re-scan setup to try again.'}
              </p>
            )}
          </section>

          <section className="card form-section" aria-labelledby="settings-about">
            <h2 id="settings-about" className="section-title">
              About
            </h2>
            <div className="about">
              <p>
                <strong>Zeleno 0.1.0</strong> is an unofficial DayZ launcher for Linux, built with
                Tauri, Rust and React.
              </p>
              <p>
                Server data comes from the public DayZSA Launcher API. Mods are subscribed and
                downloaded in Steam. Zeleno prepares the links DayZ needs and asks Steam to launch
                the game.
              </p>
              <p>
                Not affiliated with Bohemia Interactive or DayZSA Launcher. DayZ is a trademark of
                Bohemia Interactive a.s. Settings and cache stay on this computer, and Zeleno sends
                no telemetry.
              </p>
            </div>
          </section>
        </div>

        <footer className="form-foot">
          <p className="form-foot__status" role="status">
            {dirty ? 'You have unsaved changes.' : 'All changes saved.'}
          </p>
          <div className="form-foot__actions">
            <button
              type="button"
              className="btn btn--ghost"
              onClick={() => {
                setDraft(settings);
                setError(null);
              }}
              disabled={!dirty || saving}
            >
              Discard
            </button>
            <button type="submit" className="btn btn--primary" disabled={!dirty || saving}>
              {saving ? 'Saving…' : 'Save changes'}
            </button>
          </div>
        </footer>
      </form>
    </div>
  );
}
