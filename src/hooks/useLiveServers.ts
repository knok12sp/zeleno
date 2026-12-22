import { useCallback, useEffect, useRef, useState } from 'react';
import { queryServer, errorMessage } from '../lib/api';
import { runWithConcurrency } from '../lib/pool';
import type { LiveServer, Server } from '../types';

export type LiveEntry =
  | { status: 'ok'; data: LiveServer; at: number }
  | { status: 'error'; error: string; at: number };

interface CacheEntry {
  at: number;
  data?: LiveServer;
  error?: string;
}

export const LIVE_TTL_MS = 60_000;
export const LIVE_CONCURRENCY = 8;

// Shared across pages and remounts so flipping back to a page is instant.
const cache = new Map<string, CacheEntry>();

// The address is part of the key so editing a private server's query port
// invalidates its cached live result instead of showing stale data.
function cacheKey(server: Server): string {
  return `${server.id}|${server.ip}:${server.queryPort}`;
}

function toEntry(entry: CacheEntry): LiveEntry {
  return entry.data
    ? { status: 'ok', data: entry.data, at: entry.at }
    : { status: 'error', error: entry.error ?? 'No reply', at: entry.at };
}

async function probe(server: Server): Promise<CacheEntry> {
  try {
    const data = await queryServer(server.ip, server.queryPort);
    return { at: Date.now(), data };
  } catch (error) {
    return { at: Date.now(), error: errorMessage(error) || 'No reply' };
  }
}

/**
 * Queries live A2S status for the servers on the current page (limit 8 in
 * flight, 60 s cache) and exposes a manual refresh for a single server.
 */
export function useLiveServers(visible: readonly Server[]) {
  const [entries, setEntries] = useState<Record<string, LiveEntry>>({});
  const visibleRef = useRef(visible);
  visibleRef.current = visible;
  const key = visible.map(cacheKey).join('|');

  useEffect(() => {
    let cancelled = false;
    const now = Date.now();
    const cached: Record<string, LiveEntry> = {};
    const due: Server[] = [];

    for (const server of visibleRef.current) {
      const hit = cache.get(cacheKey(server));
      if (hit) cached[server.id] = toEntry(hit);
      if (!hit || now - hit.at > LIVE_TTL_MS) due.push(server);
    }

    if (Object.keys(cached).length > 0 || due.length > 0) {
      setEntries((prev) => {
        const next = { ...prev };
        for (const server of visibleRef.current) {
          const hit = cached[server.id];
          if (hit) next[server.id] = hit;
          else delete next[server.id];
        }
        return next;
      });
    }
    if (due.length === 0) return;

    void runWithConcurrency(due, LIVE_CONCURRENCY, async (server) => {
      const entry = await probe(server);
      cache.set(cacheKey(server), entry);
      if (!cancelled) {
        setEntries((prev) => ({ ...prev, [server.id]: toEntry(entry) }));
      }
    }).catch(() => undefined);

    return () => {
      cancelled = true;
    };
  }, [key]);

  const refresh = useCallback(async (server: Server) => {
    cache.delete(cacheKey(server));
    setEntries((prev) => {
      if (!(server.id in prev)) return prev;
      const next = { ...prev };
      delete next[server.id];
      return next;
    });
    const entry = await probe(server);
    cache.set(cacheKey(server), entry);
    setEntries((prev) => ({ ...prev, [server.id]: toEntry(entry) }));
  }, []);

  return { live: entries, refresh };
}
