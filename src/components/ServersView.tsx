import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
  type ReactNode,
} from 'react';
import { useLiveServers } from '../hooks/useLiveServers';
import { customDisplayName, customServerId, customToServer, formatAddress } from '../lib/custom';
import {
  DEFAULT_QUERY,
  filterServers,
  mapOptions,
  type ModFilter,
  type PerspectiveFilter,
  type ServerQuery,
  type SortKey,
} from '../lib/filter';
import { formatMap, formatNumber, formatRelativeTime } from '../lib/format';
import type {
  CustomServer,
  EnvironmentInfo,
  Server,
  ServerList,
  ToastTone,
} from '../types';
import { AddServerDialog } from './AddServerDialog';
import { ServerDetail } from './ServerDetail';
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  LockIcon,
  PlusIcon,
  RefreshIcon,
  SearchIcon,
  StarIcon,
  XIcon,
} from './icons';

interface ServersViewProps {
  mode: 'servers' | 'favorites';
  list: ServerList | null;
  loading: boolean;
  error: string | null;
  onRefresh: (force: boolean) => void;
  customServers: CustomServer[];
  env: EnvironmentInfo | null;
  favorites: ReadonlySet<string>;
  onToggleFavorite: (id: string) => void;
  onRescan: () => void;
  rescanning: boolean;
  notify: (tone: ToastTone, message: string, detail?: string) => void;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  onSaveCustom: (server: CustomServer, original: CustomServer | null) => Promise<string>;
  onRemoveCustom: (server: Server) => Promise<void>;
  onBrowse: () => void;
}

interface Filters {
  mods: ModFilter;
  perspective: PerspectiveFilter;
  openOnly: boolean;
  notFull: boolean;
  favoritesOnly: boolean;
  map: string;
  sort: SortKey;
}

const DEFAULT_FILTERS: Filters = {
  mods: DEFAULT_QUERY.mods,
  perspective: DEFAULT_QUERY.perspective,
  openOnly: DEFAULT_QUERY.openOnly,
  notFull: DEFAULT_QUERY.notFull,
  favoritesOnly: DEFAULT_QUERY.favoritesOnly,
  map: DEFAULT_QUERY.map,
  sort: DEFAULT_QUERY.sort,
};

const PAGE_SIZE = 50;

function pingTone(pingMs: number): 'good' | 'mid' | 'high' {
  if (pingMs < 80) return 'good';
  if (pingMs < 160) return 'mid';
  return 'high';
}

export function ServersView({
  mode,
  list,
  loading,
  error,
  onRefresh,
  customServers,
  env,
  favorites,
  onToggleFavorite,
  onRescan,
  rescanning,
  notify,
  selectedId,
  onSelect,
  onSaveCustom,
  onRemoveCustom,
  onBrowse,
}: ServersViewProps) {
  const [text, setText] = useState('');
  const [filters, setFilters] = useState<Filters>(DEFAULT_FILTERS);
  const [page, setPage] = useState(1);
  const [dialog, setDialog] = useState<{ editing: CustomServer | null } | null>(null);

  const searchRef = useRef<HTMLInputElement>(null);
  const rosterRef = useRef<HTMLElement>(null);

  const publicServers = list?.servers ?? EMPTY_SERVER_ARRAY;
  const customList = useMemo(() => customServers.map(customToServer), [customServers]);
  const customById = useMemo(() => {
    const map = new Map<string, CustomServer>();
    for (const custom of customServers) {
      map.set(customServerId(custom.ip, custom.gamePort), custom);
    }
    return map;
  }, [customServers]);
  const pinned = useMemo(() => new Set(customById.keys()), [customById]);
  const allServers = useMemo(
    () => [...customList, ...publicServers],
    [customList, publicServers],
  );
  const favoriteServers = useMemo(
    () => allServers.filter((server) => favorites.has(server.id)),
    [allServers, favorites],
  );
  const source = mode === 'favorites' ? favoriteServers : allServers;
  const mapCounts = useMemo(() => mapOptions(publicServers), [publicServers]);

  const query: ServerQuery = useMemo(
    () => ({
      query: text,
      map: filters.map,
      mods: filters.mods,
      perspective: filters.perspective,
      openOnly: filters.openOnly,
      notFull: filters.notFull,
      favoritesOnly: filters.favoritesOnly,
      favorites,
      sort: filters.sort,
    }),
    [text, filters, favorites],
  );

  const filtered = useMemo(
    () => filterServers(source, query, pinned),
    [source, query, pinned],
  );

  const pageCount = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
  const safePage = Math.min(page, pageCount);
  const start = (safePage - 1) * PAGE_SIZE;
  const visible = useMemo(
    () => filtered.slice(start, start + PAGE_SIZE),
    [filtered, start],
  );

  const { live, refresh: refreshLive } = useLiveServers(visible);

  const filtersActive =
    text.trim() !== '' ||
    filters.mods !== 'all' ||
    filters.perspective !== 'all' ||
    filters.openOnly ||
    filters.notFull ||
    filters.favoritesOnly ||
    filters.map !== 'all';

  function patch(next: Partial<Filters>) {
    setFilters((prev) => ({ ...prev, ...next }));
    setPage(1);
  }

  function resetFilters() {
    setText('');
    setFilters(DEFAULT_FILTERS);
    setPage(1);
  }

  const goToPage = useCallback((next: number) => {
    setPage(next);
    rosterRef.current?.scrollIntoView({ block: 'start' });
  }, []);

  // Press "/" anywhere outside a field to jump into search.
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== '/' || event.ctrlKey || event.metaKey || event.altKey) return;
      const target = event.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      ) {
        return;
      }
      if (document.querySelector('dialog[open]')) return;
      event.preventDefault();
      searchRef.current?.focus();
      searchRef.current?.select();
    }
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const selected = selectedId ? (allServers.find((server) => server.id === selectedId) ?? null) : null;

  async function handleSaveCustom(server: CustomServer, original: CustomServer | null) {
    const id = await onSaveCustom(server, original);
    // Private servers are pinned to the top, so clear filters that could hide the saved one.
    resetFilters();
    onSelect(id);
  }

  const nowSec = Math.floor(Date.now() / 1000);
  const customCount = customServers.length;
  let subtitle: string;
  if (mode === 'servers') {
    if (!list) {
      subtitle = loading ? 'Fetching servers from DayZSA Launcher…' : 'Server list unavailable.';
    } else {
      const total = allServers.length;
      const countText = filtersActive
        ? `${formatNumber(filtered.length)} of ${formatNumber(total)} servers`
        : `${formatNumber(total)} ${total === 1 ? 'server' : 'servers'}${
            customCount > 0 ? `, ${customCount} private` : ''
          }`;
      subtitle = `${countText} · Updated ${formatRelativeTime(list.fetchedAt, nowSec)}`;
    }
  } else {
    const total = favoriteServers.length;
    subtitle = filtersActive
      ? `${formatNumber(filtered.length)} of ${formatNumber(total)} ${total === 1 ? 'favorite' : 'favorites'}`
      : `${formatNumber(total)} ${total === 1 ? 'favorite' : 'favorites'}`;
  }

  function renderTags(server: Server, isCustom: boolean) {
    return (
      <span className="tags">
        {isCustom && <span className="tag">Private</span>}
        {server.firstPersonOnly && <span className="tag">1PP</span>}
        {server.password && (
          <span className="tag">
            <LockIcon size={11} />
            Password
          </span>
        )}
        {server.verdict === 'mismatch' && <span className="tag tag--flag">Version mismatch</span>}
      </span>
    );
  }

  function renderRow(server: Server) {
    const custom = customById.get(server.id) ?? null;
    const entry = live[server.id];
    const liveData = entry?.status === 'ok' ? entry.data : null;
    const name = custom ? customDisplayName(custom, liveData?.name) : server.name;
    const selectedRow = server.id === selectedId;
    const isFavorite = favorites.has(server.id);

    const players = custom ? (liveData ? liveData.players : null) : server.players;
    const maxPlayers = custom ? (liveData ? liveData.maxPlayers : null) : server.maxPlayers;
    const full = players !== null && maxPlayers !== null && maxPlayers > 0 && players >= maxPlayers;
    const pct =
      players !== null && maxPlayers !== null && maxPlayers > 0
        ? Math.min(100, Math.round((players / maxPlayers) * 100))
        : 0;

    const mapLabel = custom
      ? liveData
        ? formatMap(liveData.map)
        : null
      : formatMap(server.map);

    return (
      <li key={server.id} className={`server-row${selectedRow ? ' is-selected' : ''}`}>
        <button
          type="button"
          className="server-row__main server-link"
          onClick={() => onSelect(server.id)}
          aria-current={selectedRow ? 'true' : undefined}
        >
          <span className="server-row__title">
            <span className="server-row__name server-link__text">{name}</span>
            {renderTags(server, custom !== null)}
          </span>
          <span className="server-row__meta">
            <span className="mono">{formatAddress(server.ip, server.gamePort)}</span>
            {mapLabel && (
              <>
                <span className="server-row__dot" aria-hidden="true">
                  ·
                </span>
                <span>{mapLabel}</span>
              </>
            )}
            {server.mods.length > 0 && (
              <>
                <span className="server-row__dot" aria-hidden="true">
                  ·
                </span>
                <span>
                  {server.mods.length} {server.mods.length === 1 ? 'mod' : 'mods'}
                </span>
              </>
            )}
          </span>
        </button>

        <div className="server-row__side">
          {players !== null && maxPlayers !== null ? (
            <span className="players" title="Players online">
              <span className="players__count">
                <span className="num">{players}</span>
                <span className="players__max"> / {maxPlayers}</span>
              </span>
              <span className="meter" aria-hidden="true">
                <span
                  className={`meter__fill${full ? ' meter__fill--full' : ''}`}
                  style={{ width: `${pct}%` }}
                />
              </span>
            </span>
          ) : (
            <span
              className="players players--unknown"
              title={entry === undefined ? 'Checking live status' : 'No live reply'}
            >
              {entry === undefined ? (
                <>
                  <span aria-hidden="true">…</span>
                  <span className="sr-only">Checking live status</span>
                </>
              ) : (
                <>
                  <span aria-hidden="true">—</span>
                  <span className="sr-only">No live reply</span>
                </>
              )}
            </span>
          )}

          {entry === undefined && (
            <span className="ping ping--pending">
              <span aria-hidden="true">…</span>
              <span className="sr-only">Checking live status</span>
            </span>
          )}
          {entry?.status === 'error' && (
            <span className="ping ping--off" title={entry.error}>
              <span aria-hidden="true">—</span>
              <span className="sr-only">No reply</span>
            </span>
          )}
          {entry?.status === 'ok' && (
            <span className={`ping ping--${pingTone(entry.data.pingMs)}`}>
              {entry.data.pingMs} ms
            </span>
          )}
        </div>

        <button
          type="button"
          className="icon-btn server-row__star"
          aria-pressed={isFavorite}
          aria-label={`Favorite ${name}`}
          onClick={() => onToggleFavorite(server.id)}
        >
          <StarIcon size={17} filled={isFavorite} />
        </button>
      </li>
    );
  }

  const noServersAtAll =
    (mode === 'servers' && list !== null && allServers.length === 0) ||
    (mode === 'favorites' && favoriteServers.length === 0);

  let body: ReactNode;
  if (!list && loading) {
    body = (
      <div className="state" role="status">
        <span className="spinner" aria-hidden="true" />
        <h2>Loading servers</h2>
        <p>Fetching the DayZSA Launcher server list. This can take a few seconds.</p>
      </div>
    );
  } else if (!list && error) {
    body = (
      <div className="state" role="alert">
        <h2>Couldn’t load the server list</h2>
        <p>{error}</p>
        <button type="button" className="btn btn--primary" onClick={() => onRefresh(false)}>
          Try again
        </button>
      </div>
    );
  } else if (!list) {
    body = (
      <div className="state" role="status">
        <span className="spinner" aria-hidden="true" />
        <h2>Loading servers</h2>
      </div>
    );
  } else if (noServersAtAll && mode === 'favorites') {
    body = (
      <div className="state">
        <h2>No favorites yet</h2>
        <p>Star servers in the list and they will show up here for quick access.</p>
        <button type="button" className="btn btn--primary" onClick={onBrowse}>
          Browse servers
        </button>
      </div>
    );
  } else if (filtered.length === 0 && !filtersActive) {
    body = (
      <div className="state">
        <h2>No servers available</h2>
        <p>The server list came back empty. Try refreshing it.</p>
        <button type="button" className="btn btn--primary" onClick={() => onRefresh(true)}>
          Refresh
        </button>
      </div>
    );
  } else if (filtered.length === 0) {
    body = (
      <div className="state">
        <h2>No servers match</h2>
        <p>Try a different search, or clear the filters to see every server again.</p>
        <button type="button" className="btn btn--primary" onClick={resetFilters}>
          Clear filters
        </button>
      </div>
    );
  } else {
    const end = Math.min(start + PAGE_SIZE, filtered.length);
    body = (
      <>
        <ul className="server-list">{visible.map(renderRow)}</ul>
        <div className="pager">
          <p className="pager__status">
            Showing {formatNumber(start + 1)}–{formatNumber(end)} of {formatNumber(filtered.length)}
          </p>
          <div className="pager__controls">
            <button
              type="button"
              className="btn btn--small btn--ghost"
              onClick={() => goToPage(safePage - 1)}
              disabled={safePage <= 1}
            >
              <ChevronLeftIcon size={15} />
              Previous
            </button>
            <span className="pager__page">
              Page {safePage} of {pageCount}
            </span>
            <button
              type="button"
              className="btn btn--small btn--ghost"
              onClick={() => goToPage(safePage + 1)}
              disabled={safePage >= pageCount}
            >
              Next
              <ChevronRightIcon size={15} />
            </button>
          </div>
        </div>
      </>
    );
  }

  const dialogKey = dialog?.editing
    ? `edit-${customServerId(dialog.editing.ip, dialog.editing.gamePort)}`
    : 'add';

  return (
    <div className="view view--wide">
      <div className="page-head">
        <div className="page-head__text">
          <h1 className="page-title">{mode === 'favorites' ? 'Favorites' : 'Servers'}</h1>
          <p className="page-sub">{subtitle}</p>
        </div>
        {mode === 'servers' && (
          <div className="page-actions">
            <button
              type="button"
              className="btn btn--ghost"
              onClick={() => onRefresh(true)}
              disabled={loading}
            >
              <RefreshIcon size={15} />
              {loading && list ? 'Refreshing…' : 'Refresh'}
            </button>
            <button
              type="button"
              className="btn btn--primary"
              onClick={() => setDialog({ editing: null })}
            >
              <PlusIcon size={16} />
              Add private server
            </button>
          </div>
        )}
      </div>

      {list?.warning && (
        <div className="notice notice--warn" role="status">
          <span className="notice__dot" aria-hidden="true" />
          <p>{list.warning}</p>
        </div>
      )}
      {error && list && (
        <div className="notice notice--error" role="alert">
          <span className="notice__dot" aria-hidden="true" />
          <p>Couldn’t refresh the server list: {error}</p>
          <button
            type="button"
            className="btn btn--small btn--ghost notice__action"
            onClick={() => onRefresh(true)}
            disabled={loading}
          >
            Retry
          </button>
        </div>
      )}

      <div className="controls">
        <div className="search">
          <SearchIcon size={17} className="search__icon" />
          <input
            ref={searchRef}
            id="server-search"
            type="search"
            className="search__input"
            value={text}
            onChange={(event: ChangeEvent<HTMLInputElement>) => {
              setText(event.target.value);
              setPage(1);
            }}
            placeholder="Search by name, IP, map or mod"
            autoComplete="off"
            spellCheck={false}
            aria-label="Search servers"
          />
          {text === '' && (
            <kbd className="search__kbd" aria-hidden="true">
              /
            </kbd>
          )}
          {text !== '' && (
            <button
              type="button"
              className="icon-btn icon-btn--small search__clear"
              onClick={() => {
                setText('');
                setPage(1);
                searchRef.current?.focus();
              }}
              aria-label="Clear search"
            >
              <XIcon size={15} />
            </button>
          )}
        </div>

        <div className="controls__row">
          <div className="chips" role="group" aria-label="Filter servers">
            <button
              type="button"
              className="chip"
              aria-pressed={filters.mods === 'vanilla'}
              onClick={() => patch({ mods: filters.mods === 'vanilla' ? 'all' : 'vanilla' })}
            >
              Vanilla
            </button>
            <button
              type="button"
              className="chip"
              aria-pressed={filters.mods === 'modded'}
              onClick={() => patch({ mods: filters.mods === 'modded' ? 'all' : 'modded' })}
            >
              Modded
            </button>
            <span className="chips__sep" aria-hidden="true" />
            <button
              type="button"
              className="chip"
              aria-pressed={filters.perspective === '1pp'}
              onClick={() =>
                patch({ perspective: filters.perspective === '1pp' ? 'all' : '1pp' })
              }
            >
              1PP
            </button>
            <button
              type="button"
              className="chip"
              aria-pressed={filters.perspective === '3pp'}
              onClick={() =>
                patch({ perspective: filters.perspective === '3pp' ? 'all' : '3pp' })
              }
            >
              3PP
            </button>
            <span className="chips__sep" aria-hidden="true" />
            <button
              type="button"
              className="chip"
              aria-pressed={filters.openOnly}
              onClick={() => patch({ openOnly: !filters.openOnly })}
            >
              No password
            </button>
            <button
              type="button"
              className="chip"
              aria-pressed={filters.notFull}
              onClick={() => patch({ notFull: !filters.notFull })}
            >
              Not full
            </button>
            {mode === 'servers' && (
              <button
                type="button"
                className="chip"
                aria-pressed={filters.favoritesOnly}
                onClick={() => patch({ favoritesOnly: !filters.favoritesOnly })}
              >
                Favorites
              </button>
            )}
          </div>

          <div className="selects">
            <label className="select">
              <span className="select__label">Map</span>
              <select
                className="select__control"
                value={filters.map}
                onChange={(event) => patch({ map: event.target.value })}
              >
                <option value="all">All maps</option>
                {mapCounts.map((option) => (
                  <option key={option.key} value={option.key}>
                    {option.label} ({option.count})
                  </option>
                ))}
              </select>
            </label>
            <label className="select">
              <span className="select__label">Sort</span>
              <select
                className="select__control"
                value={filters.sort}
                onChange={(event) => patch({ sort: event.target.value as SortKey })}
              >
                <option value="players">Players, high to low</option>
                <option value="mods">Most mods first</option>
                <option value="name">Name, A to Z</option>
              </select>
            </label>
          </div>
        </div>
      </div>

      <div className="browser">
        <section className="roster" aria-labelledby="roster-heading" ref={rosterRef}>
          <h2 id="roster-heading" className="sr-only">
            Server list
          </h2>
          {body}
        </section>

        {selected ? (
          <ServerDetail
            key={selected.id}
            server={selected}
            custom={customById.get(selected.id) ?? null}
            env={env}
            isFavorite={favorites.has(selected.id)}
            onToggleFavorite={onToggleFavorite}
            onRescan={onRescan}
            rescanning={rescanning}
            onClose={() => onSelect(null)}
            live={live[selected.id]}
            onRefreshLive={() => void refreshLive(selected)}
            notify={notify}
            onEdit={(custom) => setDialog({ editing: custom })}
            onRemove={onRemoveCustom}
          />
        ) : (
          <aside className="detail detail--empty card" aria-label="Server details">
            <p className="detail__placeholder-title">Select a server</p>
            <p className="detail__placeholder-text">
              Pick a server from the list to see its live status, mods and join button.
            </p>
          </aside>
        )}
      </div>

      {dialog && (
        <AddServerDialog
          key={dialogKey}
          editing={dialog.editing}
          onClose={() => setDialog(null)}
          onSave={handleSaveCustom}
        />
      )}
    </div>
  );
}

const EMPTY_SERVER_ARRAY: Server[] = [];
