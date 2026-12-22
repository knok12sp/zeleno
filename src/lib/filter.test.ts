import { describe, expect, it } from 'vitest';
import type { Server } from '../types';
import { filterServers, mapOptions, DEFAULT_QUERY, type ServerQuery } from './filter';

function server(overrides: Partial<Server> & { id: string; name: string }): Server {
  return {
    ip: '10.0.0.1',
    gamePort: 2302,
    queryPort: 27016,
    map: 'chernarusplus',
    players: 10,
    maxPlayers: 60,
    password: false,
    firstPersonOnly: false,
    time: '12:00',
    verdict: 'verified',
    mods: [],
    ...overrides,
  };
}

const servers: Server[] = [
  server({ id: 'a', name: 'Chernarus Vanilla', players: 50, maxPlayers: 60 }),
  server({
    id: 'b',
    name: 'Deez Nuts Modded',
    ip: '203.0.113.9',
    map: 'enoch',
    players: 60,
    maxPlayers: 60,
    password: true,
    firstPersonOnly: true,
    mods: [{ name: 'Code Lock', steamWorkshopId: 1646187754 }],
  }),
  server({
    id: 'c',
    name: 'Černarus Noc',
    map: 'ChernarusPlus',
    players: 5,
    mods: [
      { name: 'CF', steamWorkshopId: 1559212036 },
      { name: 'Community Framework', steamWorkshopId: 1559212036 },
    ],
  }),
  server({ id: 'd', name: 'DayZ Namalsk', map: 'namalsk', players: 30, password: true }),
  server({
    id: 'e',
    name: 'Deer Isle Hardcore',
    ip: '198.51.100.4',
    map: 'DeerIsle',
    players: 0,
    maxPlayers: 60,
    firstPersonOnly: true,
    mods: [{ name: 'BuilderItems', steamWorkshopId: 1564026768 }],
  }),
];

function query(overrides: Partial<ServerQuery> = {}): ServerQuery {
  return {
    ...DEFAULT_QUERY,
    favorites: new Set<string>(),
    ...overrides,
  };
}

const ids = (list: Server[]) => list.map((s) => s.id);

describe('filterServers', () => {
  it('returns every server sorted by players by default', () => {
    expect(ids(filterServers(servers, query()))).toEqual(['b', 'a', 'd', 'c', 'e']);
  });

  it('filters by vanilla / modded', () => {
    expect(ids(filterServers(servers, query({ mods: 'modded' })))).toEqual(['b', 'c', 'e']);
    expect(ids(filterServers(servers, query({ mods: 'vanilla' })))).toEqual(['a', 'd']);
  });

  it('filters by perspective', () => {
    expect(ids(filterServers(servers, query({ perspective: '1pp' })))).toEqual(['b', 'e']);
    expect(ids(filterServers(servers, query({ perspective: '3pp' })))).toEqual(['a', 'd', 'c']);
  });

  it('filters password-free and not-full servers', () => {
    expect(ids(filterServers(servers, query({ openOnly: true })))).toEqual(['a', 'c', 'e']);
    expect(ids(filterServers(servers, query({ notFull: true })))).toEqual(['a', 'd', 'c', 'e']);
  });

  it('filters by normalized map, ignoring case variants', () => {
    expect(ids(filterServers(servers, query({ map: 'chernarusplus' })))).toEqual(['a', 'c']);
    expect(ids(filterServers(servers, query({ map: 'enoch' })))).toEqual(['b']);
  });

  it('filters to favorites only', () => {
    const result = filterServers(servers, query({ favoritesOnly: true, favorites: new Set(['c', 'd']) }));
    expect(ids(result)).toEqual(['d', 'c']);
  });

  it('searches names, addresses, maps and mod names case-insensitively', () => {
    expect(ids(filterServers(servers, query({ query: 'vanilla' })))).toEqual(['a']);
    expect(ids(filterServers(servers, query({ query: 'DEEZ' })))).toEqual(['b']);
    expect(ids(filterServers(servers, query({ query: '203.0.113' })))).toEqual(['b']);
    expect(ids(filterServers(servers, query({ query: 'deer isle' })))).toEqual(['e']);
    expect(ids(filterServers(servers, query({ query: 'code lock' })))).toEqual(['b']);
    expect(ids(filterServers(servers, query({ query: '1564026768' })))).toEqual(['e']);
  });

  it('matches all search tokens and ignores diacritics', () => {
    expect(ids(filterServers(servers, query({ query: 'cernarus' })))).toEqual(['c']);
    expect(ids(filterServers(servers, query({ query: 'chernarus 1pp' })))).toEqual([]);
  });

  it('sorts by name and mod count with stable tie-breakers', () => {
    expect(ids(filterServers(servers, query({ sort: 'name' })))).toEqual(['c', 'a', 'd', 'e', 'b']);
    expect(ids(filterServers(servers, query({ sort: 'mods' })))).toEqual(['c', 'b', 'e', 'a', 'd']);
  });

  it('combines filters', () => {
    const result = filterServers(
      servers,
      query({ mods: 'modded', openOnly: true, notFull: true, query: 'deer' }),
    );
    expect(ids(result)).toEqual(['e']);
  });

  it('pins private servers ahead of public ones and respects other filters', () => {
    const pinned = new Set(['e', 'c']);
    expect(ids(filterServers(servers, query(), pinned))).toEqual(['c', 'e', 'b', 'a', 'd']);
    expect(ids(filterServers(servers, query({ sort: 'name' }), pinned))).toEqual([
      'c',
      'e',
      'a',
      'd',
      'b',
    ]);
    expect(ids(filterServers(servers, query({ mods: 'vanilla' }), pinned))).toEqual(['a', 'd']);
  });
});

describe('mapOptions', () => {
  it('merges case variants and orders by server count', () => {
    expect(mapOptions(servers)).toEqual([
      { key: 'chernarusplus', label: 'Chernarus', count: 2 },
      { key: 'deerisle', label: 'Deer Isle', count: 1 },
      { key: 'enoch', label: 'Livonia', count: 1 },
      { key: 'namalsk', label: 'Namalsk', count: 1 },
    ]);
  });

  it('ignores servers without a map, like private servers', () => {
    const list = [...servers, server({ id: 'p', name: 'Private', map: '', queryPort: 2303 })];
    expect(mapOptions(list)).toHaveLength(4);
  });
});
