import { useEffect, useRef, useState } from 'react';
import {
  errorMessage,
  joinServer,
  modStatuses,
  openFolder,
  openModPage,
  subscribeMods,
} from '../lib/api';
import { customDisplayName, formatAddress } from '../lib/custom';
import { formatMap, formatVerdict } from '../lib/format';
import { installedModIds, joinEligibility } from '../lib/join';
import type {
  CustomServer,
  EnvironmentInfo,
  JoinResult,
  ModStatus,
  Server,
  ToastTone,
} from '../types';
import type { LiveEntry } from '../hooks/useLiveServers';
import {
  ArrowLeftIcon,
  DownloadIcon,
  ExternalIcon,
  FolderIcon,
  RefreshIcon,
  StarIcon,
} from './icons';

interface ServerDetailProps {
  server: Server;
  /** Set when the server was added by the user (not listed on DZSA). */
  custom: CustomServer | null;
  env: EnvironmentInfo | null;
  isFavorite: boolean;
  onToggleFavorite: (id: string) => void;
  onRescan: () => void;
  rescanning: boolean;
  onClose: () => void;
  live: LiveEntry | undefined;
  onRefreshLive: () => void;
  notify: (tone: ToastTone, message: string, detail?: string) => void;
  onEdit: (custom: CustomServer) => void;
  onRemove: (server: Server) => Promise<void>;
}

export function ServerDetail({
  server,
  custom,
  env,
  isFavorite,
  onToggleFavorite,
  onRescan,
  rescanning,
  onClose,
  live,
  onRefreshLive,
  notify,
  onEdit,
  onRemove,
}: ServerDetailProps) {
  const asideRef = useRef<HTMLElement>(null);
  const [joining, setJoining] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [subscribing, setSubscribing] = useState(false);
  const [tracked, setTracked] = useState<number[]>([]);
  const [modStates, setModStates] = useState<Record<number, ModStatus>>({});
  const [waitExpired, setWaitExpired] = useState(false);
  const [lastResult, setLastResult] = useState<JoinResult | null>(null);

  const isCustom = custom !== null;
  const liveData = live?.status === 'ok' ? live.data : null;
  const title = custom ? customDisplayName(custom, liveData?.name) : server.name;
  const eligibility = joinEligibility(server, env);
  const installed = installedModIds(env);
  const installedCount = server.mods.filter((mod) => installed.has(mod.steamWorkshopId)).length;
  const missingCount = server.mods.length - installedCount;

  const trackedKey = tracked.join(',');
  const watching = tracked.length > 0;
  const trackedReady = tracked.filter((id) => modStates[id]?.installed === true).length;
  const trackedPercent = tracked.length > 0 ? Math.round((trackedReady / tracked.length) * 100) : 0;
  const allServerModsInstalled = server.mods.every((mod) => installed.has(mod.steamWorkshopId));

  // On narrow layouts the detail card sits above the list, so bring it into view.
  useEffect(() => {
    if (window.matchMedia('(max-width: 1000px)').matches) {
      asideRef.current?.scrollIntoView({ block: 'start' });
    }
  }, []);

  // Stop watching once the environment refresh shows every mod installed.
  useEffect(() => {
    if (tracked.length > 0 && env && allServerModsInstalled) {
      setTracked([]);
      setWaitExpired(false);
    }
  }, [tracked.length, env, allServerModsInstalled]);

  // While Steam downloads the mods, poll its state; refresh the environment as soon
  // as everything is installed so the Join button unlocks on its own.
  useEffect(() => {
    if (trackedKey === '') return;
    const ids = trackedKey.split(',').map(Number);
    let cancelled = false;
    let timer: number | undefined;
    let rescanAttempts = 0;
    const deadline = Date.now() + 30 * 60_000;

    const tick = async () => {
      let allInstalled = false;
      try {
        const statuses = await modStatuses(ids);
        if (cancelled) return;
        setModStates((prev) => {
          const next = { ...prev };
          for (const status of statuses) next[status.id] = status;
          return next;
        });
        allInstalled = statuses.every((status) => status.installed);
      } catch (error) {
        if (cancelled) return;
        setTracked([]);
        notify('error', 'Lost contact with Steam while downloading mods', errorMessage(error));
        return;
      }
      if (allInstalled) {
        rescanAttempts += 1;
        if (rescanAttempts <= 4) {
          onRescan();
          timer = window.setTimeout(() => void tick(), 900);
          return;
        }
        setTracked([]);
        setWaitExpired(true);
        return;
      }
      if (Date.now() >= deadline) {
        setTracked([]);
        setWaitExpired(true);
        return;
      }
      timer = window.setTimeout(() => void tick(), 1500);
    };

    void tick();
    return () => {
      cancelled = true;
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [trackedKey, onRescan, notify]);

  async function handleJoin() {
    if (!eligibility.allowed || joining) return;
    setJoining(true);
    try {
      const result = await joinServer({
        ip: server.ip,
        gamePort: server.gamePort,
        mods: server.mods.map((mod) => mod.steamWorkshopId),
      });
      setLastResult(result);
      notify('ok', result.message);
    } catch (error) {
      notify('error', 'Could not launch DayZ', errorMessage(error));
    } finally {
      setJoining(false);
    }
  }

  function handleOpenMod(workshopId: number) {
    void openModPage(workshopId).catch((error) => {
      notify('error', 'Could not open the Steam Workshop page', errorMessage(error));
    });
  }

  async function handleGetMissingMods() {
    if (subscribing || watching) return;
    const ids = server.mods
      .filter((mod) => !installed.has(mod.steamWorkshopId))
      .map((mod) => mod.steamWorkshopId);
    if (ids.length === 0) return;
    setSubscribing(true);
    try {
      const result = await subscribeMods(ids);
      const failed = new Set(result.failed);
      const active = ids.filter((id) => !failed.has(id));
      if (failed.size > 0) {
        notify(
          'error',
          `Steam could not subscribe to ${failed.size} ${failed.size === 1 ? 'mod' : 'mods'}.`,
          'Try again, or use Open in Steam on the ones that failed.',
        );
      }
      if (active.length > 0) {
        setWaitExpired(false);
        setTracked(active);
        if (failed.size === 0) {
          const count = active.length;
          notify(
            'info',
            result.newlySubscribed > 0
              ? `Steam is downloading ${count} ${count === 1 ? 'mod' : 'mods'}.`
              : `Checking ${count} subscribed ${count === 1 ? 'mod' : 'mods'} with Steam.`,
            'Join unlocks by itself when the downloads finish.',
          );
        }
      }
    } catch (error) {
      notify('error', 'Could not get the missing mods from Steam', errorMessage(error));
    } finally {
      setSubscribing(false);
    }
  }

  function handleOpenFolder() {
    void openFolder('workshop').catch((error) => {
      notify('error', 'Could not open the Workshop folder', errorMessage(error));
    });
  }

  async function handleRemove() {
    if (removing) return;
    setRemoving(true);
    try {
      await onRemove(server);
    } catch (error) {
      notify('error', 'Could not remove the private server', errorMessage(error));
      setRemoving(false);
    }
  }

  const liveState = live === undefined ? 'checking' : live.status === 'ok' ? 'ok' : 'off';
  const mapTag = isCustom
    ? liveData
      ? formatMap(liveData.map)
      : 'Private'
    : formatMap(server.map);
  const blocking = !eligibility.allowed;
  const joinDisabled = joining || removing;

  return (
    <aside ref={asideRef} className="detail card" aria-label={`Details for ${title}`}>
      <button type="button" className="back-link detail__back" onClick={onClose}>
        <ArrowLeftIcon size={15} />
        Back to list
      </button>

      <div className="detail__top">
        <div className="tags detail__tags">
          <span className="tag">{mapTag}</span>
          {isCustom && liveData && <span className="tag">Private</span>}
          {server.firstPersonOnly && <span className="tag">1PP</span>}
          {server.password && <span className="tag">Password</span>}
          {server.verdict === 'mismatch' && <span className="tag tag--flag">Version mismatch</span>}
        </div>
        <button
          type="button"
          className="icon-btn detail__star"
          aria-pressed={isFavorite}
          aria-label={`Favorite ${title}`}
          onClick={() => onToggleFavorite(server.id)}
        >
          <StarIcon size={18} filled={isFavorite} />
        </button>
      </div>

      <h2 className="detail__title">{title}</h2>
      <p className="detail__addr mono">{formatAddress(server.ip, server.gamePort)}</p>
      {isCustom && (
        <p className="detail__note">
          Not listed on DayZSA Launcher. Live players and ping use query port {server.queryPort}.
        </p>
      )}

      <div className={`live live--${liveState}`} role="status">
        <span className="live__dot" aria-hidden="true" />
        <span className="live__text">
          {liveState === 'checking' && 'Checking live status…'}
          {liveState === 'ok' && liveData && (
            <>
              Online · {liveData.players} / {liveData.maxPlayers} players · {liveData.pingMs} ms
            </>
          )}
          {liveState === 'off' && (
            <>
              No reply from the server
              {live && live.status === 'error' && (
                <span className="sr-only">: {live.error}</span>
              )}
            </>
          )}
        </span>
        <button
          type="button"
          className="icon-btn icon-btn--small live__refresh"
          onClick={onRefreshLive}
          aria-label={`Refresh live status for ${title}`}
          title="Refresh live status"
        >
          <RefreshIcon size={15} />
        </button>
      </div>

      <button
        type="button"
        className="btn btn--primary btn--join"
        onClick={() => void handleJoin()}
        disabled={joinDisabled}
        aria-disabled={blocking && !joinDisabled ? true : undefined}
        aria-describedby={blocking ? 'join-reason' : undefined}
      >
        {joining ? 'Launching DayZ…' : 'Join server'}
      </button>
      {blocking && (
        <p id="join-reason" className="join-reason">
          {eligibility.reason}
        </p>
      )}

      {lastResult && (
        <details className="command">
          <summary>Launch arguments</summary>
          <code>{lastResult.command.join(' ')}</code>
        </details>
      )}

      <dl className="facts">
        <div className="facts__row">
          <dt>Password</dt>
          <dd>{isCustom ? 'Asked in DayZ' : server.password ? 'Yes' : 'No'}</dd>
        </div>
        <div className="facts__row">
          <dt>Perspective</dt>
          <dd>
            {isCustom
              ? 'Unknown'
              : server.firstPersonOnly
                ? 'First person only'
                : 'Third person allowed'}
          </dd>
        </div>
        <div className="facts__row">
          <dt>In-game time</dt>
          <dd className="mono">{isCustom ? '—' : server.time || '—'}</dd>
        </div>
        <div className="facts__row">
          <dt>DZSA verdict</dt>
          <dd>
            {isCustom
              ? 'Not listed on DZSA'
              : (formatVerdict(server.verdict) ?? 'Not rated yet')}
          </dd>
        </div>
      </dl>

      <section className="mods-section" aria-labelledby="detail-mods-title">
        <div className="mods-section__head">
          <h3 id="detail-mods-title" className="section-title">
            Mods
          </h3>
          <div className="mods-section__actions">
            <button
              type="button"
              className="btn btn--small btn--ghost"
              onClick={onRescan}
              disabled={rescanning}
            >
              <RefreshIcon size={14} />
              {rescanning ? 'Scanning…' : 'Re-scan'}
            </button>
            {env?.workshopDir && (
              <button type="button" className="btn btn--small btn--ghost" onClick={handleOpenFolder}>
                <FolderIcon size={14} />
                Open folder
              </button>
            )}
          </div>
        </div>

        {server.mods.length === 0 ? (
          <p className="mods-empty">No mods needed for this server.</p>
        ) : (
          <>
            <p className="mods-summary">
              {env
                ? `${installedCount} of ${server.mods.length} installed${
                    missingCount > 0 ? ` · ${missingCount} missing` : ''
                  }`
                : 'Checking installed mods…'}
            </p>
            {missingCount > 0 && env && watching && (
              <div className="mods-progress" role="status">
                <div className="mods-progress__row">
                  <span>
                    {trackedReady >= tracked.length
                      ? 'Finishing up with Steam…'
                      : `Steam is downloading the missing mods — ${trackedReady} of ${tracked.length} ready`}
                  </span>
                  <span className="mods-progress__pct">{trackedPercent}%</span>
                </div>
                <span className="meter meter--wide" aria-hidden="true">
                  <span className="meter__fill" style={{ width: `${trackedPercent}%` }} />
                </span>
              </div>
            )}
            {missingCount > 0 && env && !watching && (
              <>
                <p className="mods-hint">
                  Get the missing mods through Steam. Zeleno subscribes for you and Join unlocks
                  when the downloads finish. You can also open a single mod’s page in Steam.
                </p>
                <button
                  type="button"
                  className="btn btn--small btn--primary mods-bulk"
                  onClick={() => void handleGetMissingMods()}
                  disabled={subscribing}
                >
                  <DownloadIcon size={14} />
                  {subscribing
                    ? 'Asking Steam…'
                    : `Get ${missingCount} missing ${missingCount === 1 ? 'mod' : 'mods'}`}
                </button>
              </>
            )}
            {waitExpired && missingCount > 0 && !watching && (
              <p className="mods-hint">
                Steam is still working on the downloads. Press Re-scan when they finish.
              </p>
            )}
            <ul className="mod-list">
              {server.mods.map((mod) => {
                const steam = modStates[mod.steamWorkshopId];
                const isInstalled =
                  installed.has(mod.steamWorkshopId) || steam?.installed === true;
                const state = !env
                  ? 'unknown'
                  : isInstalled
                    ? 'ok'
                    : steam?.downloading
                      ? 'downloading'
                      : steam?.subscribed || steam?.downloadPending || steam?.needsUpdate
                        ? 'queued'
                        : 'missing';
                const stateLabel =
                  state === 'ok'
                    ? 'Installed'
                    : state === 'downloading'
                      ? 'Downloading'
                      : state === 'queued'
                        ? 'Queued'
                        : state === 'missing'
                          ? 'Missing'
                          : 'Checking';
                return (
                  <li key={mod.steamWorkshopId} className={`mod-row mod-row--${state}`}>
                    <span className="mod-row__dot" aria-hidden="true" />
                    <div className="mod-row__text">
                      <span className="mod-row__name">{mod.name}</span>
                      <span className="mod-row__id mono">ID {mod.steamWorkshopId}</span>
                    </div>
                    <span className="mod-row__state">{stateLabel}</span>
                    {state === 'missing' && (
                      <button
                        type="button"
                        className="btn btn--small btn--ghost mod-row__open"
                        onClick={() => handleOpenMod(mod.steamWorkshopId)}
                        aria-label={`Open in Steam: ${mod.name}`}
                      >
                        <ExternalIcon size={13} />
                        Open in Steam
                      </button>
                    )}
                  </li>
                );
              })}
            </ul>
          </>
        )}
      </section>

      {custom && (
        <div className="detail__footer">
          <button
            type="button"
            className="btn btn--small btn--ghost"
            onClick={() => onEdit(custom)}
            disabled={removing || joining}
          >
            Edit private server
          </button>
          <button
            type="button"
            className="btn btn--small btn--ghost btn--danger"
            onClick={() => void handleRemove()}
            disabled={removing || joining}
          >
            {removing ? 'Removing…' : 'Remove private server'}
          </button>
        </div>
      )}
    </aside>
  );
}
