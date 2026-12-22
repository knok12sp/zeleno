import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ModsView } from './components/ModsView';
import { ServersView } from './components/ServersView';
import { SettingsView } from './components/SettingsView';
import { Toasts } from './components/Toasts';
import { TopBar } from './components/TopBar';
import {
  detectEnvironment,
  errorMessage,
  fetchServers,
  getSettings,
  saveSettings,
} from './lib/api';
import { customServerId } from './lib/custom';
import type {
  CustomServer,
  EnvironmentInfo,
  Server,
  ServerList,
  Settings,
  Toast,
  ToastTone,
  View,
} from './types';

const NO_CUSTOM_SERVERS: CustomServer[] = [];

interface PersistWaiter {
  resolve: (saved: Settings) => void;
  reject: (error: unknown) => void;
}

export default function App() {
  const [view, setView] = useState<View>('servers');
  const [settings, setSettings] = useState<Settings | null>(null);
  const [env, setEnv] = useState<EnvironmentInfo | null>(null);
  const [envLoading, setEnvLoading] = useState(true);
  const [list, setList] = useState<ServerList | null>(null);
  const [listLoading, setListLoading] = useState(true);
  const [listError, setListError] = useState<string | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [rescanning, setRescanning] = useState(false);
  const [toasts, setToasts] = useState<Toast[]>([]);

  const settingsRef = useRef<Settings | null>(null);
  const toastSeq = useRef(0);
  const booted = useRef(false);
  const serversBooted = useRef(false);
  const persistQueue = useRef<{
    pending: Settings | null;
    saving: boolean;
    waiters: PersistWaiter[];
  }>({ pending: null, saving: false, waiters: [] });

  const applySettings = useCallback((next: Settings | null) => {
    settingsRef.current = next;
    setSettings(next);
  }, []);

  const notify = useCallback((tone: ToastTone, message: string, detail?: string) => {
    toastSeq.current += 1;
    const toast: Toast = { id: toastSeq.current, tone, message, detail };
    setToasts((prev) => [...prev.slice(-3), toast]);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((toast) => toast.id !== id));
  }, []);

  // A fresh cache is shown instantly, then silently checked once per launch so
  // servers added since the last fetch show up without pressing Refresh.
  const revalidateServers = useCallback(async () => {
    try {
      setList(await fetchServers(true));
    } catch {
      // Keep the list already on screen; a manual Refresh surfaces errors.
    }
  }, []);

  const loadServers = useCallback(async (force: boolean) => {
    setListLoading(true);
    setListError(null);
    try {
      setList(await fetchServers(force));
    } catch (error) {
      setListError(errorMessage(error));
    } finally {
      setListLoading(false);
    }
  }, []);

  const rescan = useCallback(async () => {
    setRescanning(true);
    setEnvLoading(true);
    try {
      setEnv(await detectEnvironment());
      notify('ok', 'Steam setup re-scanned.');
    } catch (error) {
      notify('error', 'Could not re-check your Steam setup', errorMessage(error));
    } finally {
      setRescanning(false);
      setEnvLoading(false);
    }
  }, [notify]);

  // Background saves (favorites, private servers) run one at a time and always
  // send the newest settings snapshot; waiters resolve once their batch is saved.
  const flushPersist = useCallback(async (): Promise<void> => {
    const queue = persistQueue.current;
    if (queue.saving || !queue.pending) return;
    queue.saving = true;
    const target = queue.pending;
    queue.pending = null;
    const waiters = queue.waiters;
    queue.waiters = [];
    try {
      const saved = await saveSettings(target);
      if (!persistQueue.current.pending) applySettings(saved);
      for (const waiter of waiters) waiter.resolve(saved);
    } catch (error) {
      for (const waiter of waiters) waiter.reject(error);
      if (!persistQueue.current.pending) {
        notify('error', 'Could not save your changes', errorMessage(error));
        try {
          applySettings(await getSettings());
        } catch {
          // Keep the optimistic state; the next save will reconcile it.
        }
      }
    } finally {
      queue.saving = false;
      if (queue.pending) void flushPersist();
    }
  }, [applySettings, notify]);

  const enqueueSettings = useCallback(
    (next: Settings): Promise<Settings> => {
      const queue = persistQueue.current;
      queue.pending = next;
      return new Promise<Settings>((resolve, reject) => {
        queue.waiters.push({ resolve, reject });
        void flushPersist();
      });
    },
    [flushPersist],
  );

  const toggleFavorite = useCallback(
    (id: string) => {
      const current = settingsRef.current;
      if (!current) return;
      const favorites = current.favorites.includes(id)
        ? current.favorites.filter((favorite) => favorite !== id)
        : [...current.favorites, id];
      const next: Settings = { ...current, favorites };
      applySettings(next);
      void enqueueSettings(next).catch(() => undefined);
    },
    [applySettings, enqueueSettings],
  );

  const updateCustomServers = useCallback(
    (updater: (current: Settings) => Settings): Promise<Settings> => {
      const current = settingsRef.current;
      if (!current) {
        return Promise.reject(new Error('Settings are still loading. Try again in a moment.'));
      }
      // Throwing inside the updater aborts before anything is applied (e.g. duplicates).
      const next = updater(current);
      applySettings(next);
      return enqueueSettings(next);
    },
    [applySettings, enqueueSettings],
  );

  const saveCustomServer = useCallback(
    async (server: CustomServer, original: CustomServer | null): Promise<string> => {
      const originalId = original ? customServerId(original.ip, original.gamePort) : null;
      const nextId = customServerId(server.ip, server.gamePort);
      await updateCustomServers((current) => {
        if (
          current.customServers.some((item) => {
            const id = customServerId(item.ip, item.gamePort);
            return id === nextId && id !== originalId;
          })
        ) {
          throw new Error('That server is already in your list.');
        }
        if (originalId === null) {
          return { ...current, customServers: [...current.customServers, server] };
        }
        return {
          ...current,
          customServers: current.customServers.map((item) =>
            customServerId(item.ip, item.gamePort) === originalId ? server : item,
          ),
          favorites:
            originalId === nextId
              ? current.favorites
              : current.favorites.map((id) => (id === originalId ? nextId : id)),
        };
      });
      notify('ok', original ? 'Private server updated.' : 'Private server added.');
      return nextId;
    },
    [updateCustomServers, notify],
  );

  const removeCustomServer = useCallback(
    async (server: Server): Promise<void> => {
      await updateCustomServers((current) => ({
        ...current,
        customServers: current.customServers.filter(
          (item) => customServerId(item.ip, item.gamePort) !== server.id,
        ),
        favorites: current.favorites.filter((id) => id !== server.id),
      }));
      setSelectedId((prev) => (prev === server.id ? null : prev));
      notify('ok', `Removed ${server.name}.`);
    },
    [updateCustomServers, notify],
  );

  const saveUserSettings = useCallback(
    async (next: Settings): Promise<Settings> => {
      const saved = await saveSettings(next);
      applySettings(saved);
      try {
        setEnv(await detectEnvironment());
      } catch (error) {
        notify(
          'error',
          'Settings saved, but the Steam setup could not be re-checked',
          errorMessage(error),
        );
      }
      return saved;
    },
    [applySettings, notify],
  );

  useEffect(() => {
    if (booted.current) return;
    booted.current = true;
    void (async () => {
      const [settingsResult, envResult] = await Promise.allSettled([
        getSettings(),
        detectEnvironment(),
      ]);
      if (settingsResult.status === 'fulfilled') applySettings(settingsResult.value);
      else notify('error', 'Could not load settings', errorMessage(settingsResult.reason));
      if (envResult.status === 'fulfilled') setEnv(envResult.value);
      else notify('error', 'Could not check your Steam setup', errorMessage(envResult.reason));
      setEnvLoading(false);
    })();
  }, [applySettings, notify]);

  useEffect(() => {
    if (serversBooted.current) return;
    serversBooted.current = true;
    void (async () => {
      setListLoading(true);
      setListError(null);
      try {
        const result = await fetchServers(false);
        setList(result);
        if (result.source === 'cache' && !result.stale) void revalidateServers();
      } catch (error) {
        setListError(errorMessage(error));
      } finally {
        setListLoading(false);
      }
    })();
  }, [revalidateServers]);

  const favorites = useMemo(() => new Set(settings?.favorites ?? []), [settings]);
  const customServers = settings?.customServers ?? NO_CUSTOM_SERVERS;
  // Only count favorites that still exist, matching what the Favorites view can show.
  const favoriteCount = useMemo(() => {
    if (!list) return favorites.size;
    const present = new Set<string>(list.servers.map((server) => server.id));
    for (const custom of customServers) present.add(customServerId(custom.ip, custom.gamePort));
    return [...favorites].filter((id) => present.has(id)).length;
  }, [favorites, list, customServers]);

  function handleNavigate(next: View) {
    if (next !== view) setSelectedId(null);
    setView(next);
  }

  return (
    <>
      <a className="skip-link" href="#main-content">
        Skip to main content
      </a>
      <div className="app">
        <TopBar
          view={view}
          onNavigate={handleNavigate}
          env={env}
          envLoading={envLoading}
          favoriteCount={favoriteCount}
        />
        <main className="main" id="main-content" tabIndex={-1}>
          {view === 'servers' || view === 'favorites' ? (
            <ServersView
              key={view}
              mode={view}
              list={list}
              loading={listLoading}
              error={listError}
              onRefresh={(force) => {
                void loadServers(force);
              }}
              customServers={customServers}
              env={env}
              favorites={favorites}
              onToggleFavorite={toggleFavorite}
              onRescan={rescan}
              rescanning={rescanning}
              notify={notify}
              selectedId={selectedId}
              onSelect={setSelectedId}
              onSaveCustom={saveCustomServer}
              onRemoveCustom={removeCustomServer}
              onBrowse={() => handleNavigate('servers')}
            />
          ) : view === 'mods' ? (
            <ModsView
              env={env}
              envLoading={envLoading}
              onRescan={rescan}
              rescanning={rescanning}
              notify={notify}
            />
          ) : (
            <SettingsView
              settings={settings}
              env={env}
              envLoading={envLoading}
              rescanning={rescanning}
              onRescan={rescan}
              onSave={saveUserSettings}
              notify={notify}
            />
          )}
        </main>
        <Toasts toasts={toasts} onDismiss={dismissToast} />
      </div>
    </>
  );
}
