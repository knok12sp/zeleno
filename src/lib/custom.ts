import type { CustomServer, ModRef, Server } from '../types';

export const MAX_CUSTOM_MODS = 256;
const MAX_HOST_LEN = 253;
const MAX_U32 = 4_294_967_295;
const HOST_CHARS = /^[A-Za-z0-9._:-]+$/;

export type BuildResult =
  | { ok: true; value: CustomServer }
  | { ok: false; field: 'address' | 'name' | 'queryPort' | 'mods'; error: string };

export interface CustomServerDraft {
  address: string;
  name: string;
  queryPort: string;
  mods: string;
}

/** Mirrors the Rust `validate_host` rules so the dialog can explain mistakes inline. */
export function hostError(host: string): string | null {
  if (host.length === 0) return 'Enter the server address, like 203.0.113.10:2302.';
  if (host.length > MAX_HOST_LEN) return 'The address is too long.';
  if (!HOST_CHARS.test(host)) {
    return 'The address can only contain letters, numbers, dots, dashes, underscores and colons.';
  }
  if (host.startsWith('.') || host.startsWith('-') || host.endsWith('.') || host.endsWith('-')) {
    return 'That address has an invalid format.';
  }
  if (host.includes('..')) return 'That address has an invalid format.';
  return null;
}

function parsePort(text: string): number | null {
  if (!/^\d{1,5}$/.test(text)) return null;
  const port = Number(text);
  return port >= 1 && port <= 65535 ? port : null;
}

export type AddressResult =
  | { ok: true; ip: string; gamePort: number }
  | { ok: false; error: string };

/** Parses `host:port` or `[ipv6]:port` into a validated host and game port. */
export function parseAddress(input: string): AddressResult {
  const text = input.trim();
  if (text.length === 0) {
    return { ok: false, error: 'Enter the server address, like 203.0.113.10:2302.' };
  }
  if (/\s/.test(text)) {
    return {
      ok: false,
      error:
        "That looks like a server name. Enter the server's address and game port instead, like 203.0.113.10:2302.",
    };
  }

  let host: string;
  let portText: string;
  if (text.startsWith('[')) {
    const match = /^\[([^\]]+)\]:(\d+)$/.exec(text);
    if (!match) return { ok: false, error: 'Use the format [ipv6-address]:port, like [2001:db8::1]:2302.' };
    host = match[1];
    portText = match[2];
  } else {
    const parts = text.split(':');
    if (parts.length === 1) {
      return { ok: false, error: 'Add the game port after the address, like 203.0.113.10:2302.' };
    }
    if (parts.length > 2) {
      return { ok: false, error: 'Put IPv6 addresses in brackets, like [2001:db8::1]:2302.' };
    }
    host = parts[0];
    portText = parts[1];
  }

  const badHost = hostError(host);
  if (badHost) return { ok: false, error: badHost };
  const gamePort = parsePort(portText);
  if (gamePort === null) {
    return { ok: false, error: 'The game port must be a number between 1 and 65535.' };
  }
  return { ok: true, ip: host, gamePort };
}

export type ModIdsResult = { ok: true; ids: number[] } | { ok: false; error: string };

/**
 * Accepts Workshop IDs separated by commas, spaces or semicolons, and full
 * Steam Workshop links (the `id=` query parameter is used).
 */
export function parseModIds(input: string): ModIdsResult {
  const tokens = input.split(/[\s,;]+/).filter(Boolean);
  const ids: number[] = [];
  const seen = new Set<number>();
  for (const token of tokens) {
    const fromUrl = /[?&]id=(\d+)/.exec(token);
    const digits = fromUrl ? fromUrl[1] : token;
    if (!/^\d+$/.test(digits)) {
      const shown = token.length > 32 ? `${token.slice(0, 32)}…` : token;
      return { ok: false, error: `"${shown}" is not a Workshop ID. Use numbers like 1559212036.` };
    }
    const id = Number(digits);
    if (id < 1 || id > MAX_U32) {
      return { ok: false, error: 'Workshop IDs must be between 1 and 4294967295.' };
    }
    if (!seen.has(id)) {
      seen.add(id);
      ids.push(id);
    }
    if (ids.length > MAX_CUSTOM_MODS) {
      return { ok: false, error: `Too many mods (limit ${MAX_CUSTOM_MODS}).` };
    }
  }
  return { ok: true, ids };
}

/** Formats host and port the way `-connect=` and the UI show it (IPv6 in brackets). */
export function formatAddress(ip: string, gamePort: number): string {
  return ip.includes(':') ? `[${ip}]:${gamePort}` : `${ip}:${gamePort}`;
}

export function defaultQueryPort(gamePort: number): number {
  return gamePort < 65535 ? gamePort + 1 : gamePort;
}

/** Uses the live server name while a private server still has the default label. */
export function customDisplayName(custom: CustomServer, liveName?: string | null): string {
  const live = liveName?.trim();
  if (custom.name === 'Private server' && live) return live;
  return custom.name;
}

export function customServerId(ip: string, gamePort: number): string {
  return `custom:${ip.toLowerCase()}:${gamePort}`;
}

export function customToServer(custom: CustomServer): Server {
  return {
    id: customServerId(custom.ip, custom.gamePort),
    name: custom.name,
    ip: custom.ip,
    gamePort: custom.gamePort,
    queryPort: custom.queryPort ?? defaultQueryPort(custom.gamePort),
    map: '',
    players: 0,
    maxPlayers: 0,
    password: false,
    firstPersonOnly: false,
    time: '',
    verdict: null,
    mods: custom.mods,
  };
}

/** Validates the add/edit dialog fields and returns a normalized private server. */
export function buildCustomServer(draft: CustomServerDraft): BuildResult {
  const address = parseAddress(draft.address);
  if (!address.ok) return { ok: false, field: 'address', error: address.error };

  const name = draft.name.replace(/\s+/g, ' ').trim();
  if (name.length > 80) {
    return { ok: false, field: 'name', error: 'The name must be at most 80 characters.' };
  }

  let queryPort: number | null = null;
  const queryText = draft.queryPort.trim();
  if (queryText.length > 0) {
    queryPort = parsePort(queryText);
    if (queryPort === null) {
      return {
        ok: false,
        field: 'queryPort',
        error: 'The query port must be a number between 1 and 65535, or empty to use the game port + 1.',
      };
    }
  }

  const mods = parseModIds(draft.mods);
  if (!mods.ok) return { ok: false, field: 'mods', error: mods.error };
  const refs: ModRef[] = mods.ids.map((id) => ({ name: `Workshop #${id}`, steamWorkshopId: id }));

  return {
    ok: true,
    value: {
      name: name.length > 0 ? name : 'Private server',
      ip: address.ip,
      gamePort: address.gamePort,
      queryPort,
      mods: refs,
    },
  };
}
