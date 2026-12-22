// Mirrors src-tauri/src/model.rs. Keep the two in sync.

export interface ModRef {
  name: string;
  steamWorkshopId: number;
}

export interface Server {
  id: string;
  name: string;
  ip: string;
  gamePort: number;
  queryPort: number;
  map: string;
  players: number;
  maxPlayers: number;
  password: boolean;
  firstPersonOnly: boolean;
  time: string;
  verdict: string | null;
  mods: ModRef[];
}

export interface ServerList {
  servers: Server[];
  fetchedAt: number;
  stale: boolean;
  source: 'network' | 'cache';
  warning: string | null;
}

export interface LaunchFlags {
  noSplash: boolean;
  noPause: boolean;
}

export type LauncherKind = 'auto' | 'native' | 'flatpak';

/** A server the user added by address; it is not listed on DayZSA Launcher. */
export interface CustomServer {
  name: string;
  ip: string;
  gamePort: number;
  /** Live-query (A2S) port; null means "use gamePort + 1". */
  queryPort: number | null;
  mods: ModRef[];
}

export interface Settings {
  profileName: string;
  steamRoot: string | null;
  launcher: LauncherKind;
  launchFlags: LaunchFlags;
  extraArgs: string;
  favorites: string[];
  customServers: CustomServer[];
}

export interface SteamLibrary {
  path: string;
  dayzDir: string | null;
  workshopDir: string | null;
}

export interface InstalledMod {
  id: number;
  name: string | null;
  path: string;
}

export type DiagnosticStatus = 'ok' | 'warn' | 'error';

export interface Diagnostic {
  label: string;
  status: DiagnosticStatus;
  detail: string;
}

export interface EnvironmentInfo {
  steamRoots: string[];
  libraries: SteamLibrary[];
  dayzDir: string | null;
  workshopDir: string | null;
  launcher: 'native' | 'flatpak' | 'none';
  steamBinary: string | null;
  protonVersions: string[];
  installedMods: InstalledMod[];
  diagnostics: Diagnostic[];
  configPath: string;
  cachePath: string;
}

export interface JoinRequest {
  ip: string;
  gamePort: number;
  mods: number[];
}

export interface JoinResult {
  command: string[];
  links: number;
  modCount: number;
  message: string;
}

export interface LiveServer {
  name: string;
  map: string;
  players: number;
  maxPlayers: number;
  bots: number;
  pingMs: number;
  gamePort: number | null;
  keywords: string | null;
}

/** Mirrors workshop.rs ModStatus / SubscribeResult. */
export interface ModStatus {
  id: number;
  subscribed: boolean;
  installed: boolean;
  downloading: boolean;
  downloadPending: boolean;
  needsUpdate: boolean;
  downloaded: number;
  total: number;
}

export interface SubscribeResult {
  requested: number;
  alreadySubscribed: number;
  newlySubscribed: number;
  failed: number[];
}

export type View = 'servers' | 'favorites' | 'mods' | 'settings';

export type FolderKind = 'dayz' | 'workshop' | 'config' | 'cache';

export type ToastTone = 'ok' | 'error' | 'info';

export interface Toast {
  id: number;
  tone: ToastTone;
  message: string;
  detail?: string;
}
