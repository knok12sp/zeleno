import type { Server } from '../types';
import { formatMap, normalizeMap } from './format';

export type ModFilter = 'all' | 'vanilla' | 'modded';
export type PerspectiveFilter = 'all' | '1pp' | '3pp';
export type SortKey = 'players' | 'name' | 'mods';

/** Pure filter/sort state. Uncontrolled text lives in the view. */
export interface ServerQuery {
  query: string;
  /** Normalized map key, or 'all'. */
  map: string;
  mods: ModFilter;
  perspective: PerspectiveFilter;
  openOnly: boolean;
  notFull: boolean;
  favoritesOnly: boolean;
  favorites: ReadonlySet<string>;
  sort: SortKey;
}

export const DEFAULT_QUERY: Omit<ServerQuery, 'favorites'> = {
  query: '',
  map: 'all',
  mods: 'all',
  perspective: 'all',
  openOnly: false,
  notFull: false,
  favoritesOnly: false,
  sort: 'players',
};

const fold = (value: string) =>
  value.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();

// Building the search haystack over ~10k servers on every keystroke is wasteful,
// so it is cached per server object.
const haystacks = new WeakMap<Server, string>();

function haystack(server: Server): string {
  let text = haystacks.get(server);
  if (text === undefined) {
    const mods = server.mods
      .map((mod) => `${mod.name} ${mod.steamWorkshopId}`)
      .join(' ');
    text = fold(
      `${server.name} ${server.ip} ${server.map} ${formatMap(server.map)} ${mods}`,
    );
    haystacks.set(server, text);
  }
  return text;
}

function compareName(a: Server, b: Server): number {
  return a.name.localeCompare(b.name, 'en', { sensitivity: 'base', numeric: true });
}

const NO_PINNED: ReadonlySet<string> = new Set();

/**
 * `pinned` ids (private servers) sort ahead of public ones; the chosen sort
 * still applies within each group.
 */
export function filterServers(
  servers: readonly Server[],
  q: ServerQuery,
  pinned: ReadonlySet<string> = NO_PINNED,
): Server[] {
  const tokens = fold(q.query).split(/\s+/).filter(Boolean);
  const mapKey = q.map === 'all' ? null : normalizeMap(q.map);

  const result = servers.filter((server) => {
    if (q.favoritesOnly && !q.favorites.has(server.id)) return false;
    if (mapKey !== null && normalizeMap(server.map) !== mapKey) return false;
    if (q.mods === 'vanilla' && server.mods.length > 0) return false;
    if (q.mods === 'modded' && server.mods.length === 0) return false;
    if (q.perspective === '1pp' && !server.firstPersonOnly) return false;
    if (q.perspective === '3pp' && server.firstPersonOnly) return false;
    if (q.openOnly && server.password) return false;
    if (q.notFull && server.players >= server.maxPlayers) return false;
    if (tokens.length > 0) {
      const text = haystack(server);
      for (const token of tokens) {
        if (!text.includes(token)) return false;
      }
    }
    return true;
  });

  result.sort((a, b) => {
    const pinA = pinned.has(a.id);
    const pinB = pinned.has(b.id);
    if (pinA !== pinB) return pinA ? -1 : 1;
    switch (q.sort) {
      case 'name':
        return compareName(a, b);
      case 'mods': {
        const diff = b.mods.length - a.mods.length;
        if (diff !== 0) return diff;
        const players = b.players - a.players;
        return players !== 0 ? players : compareName(a, b);
      }
      case 'players':
      default: {
        const diff = b.players - a.players;
        return diff !== 0 ? diff : compareName(a, b);
      }
    }
  });

  return result;
}

export interface MapOption {
  key: string;
  label: string;
  count: number;
}

export function mapOptions(servers: readonly Server[]): MapOption[] {
  const counts = new Map<string, number>();
  for (const server of servers) {
    // Private servers have no map until a live query answers.
    if (server.map.trim() === '') continue;
    const key = normalizeMap(server.map);
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  return [...counts.entries()]
    .map(([key, count]) => ({ key, label: formatMap(key), count }))
    .sort((a, b) => b.count - a.count || a.label.localeCompare(b.label, 'en'));
}
