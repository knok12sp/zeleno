import { invoke } from '@tauri-apps/api/core';
import type {
  EnvironmentInfo,
  FolderKind,
  JoinRequest,
  JoinResult,
  LiveServer,
  ModStatus,
  ServerList,
  Settings,
  SubscribeResult,
} from '../types';

// Argument keys are camelCase on the JS side; Tauri maps them to the snake_case
// Rust parameters of the same command.
export const getSettings = () => invoke<Settings>('get_settings');

export const saveSettings = (settings: Settings) =>
  invoke<Settings>('save_settings', { settings });

export const detectEnvironment = () => invoke<EnvironmentInfo>('detect_environment');

export const fetchServers = (force: boolean) => invoke<ServerList>('fetch_servers', { force });

export const queryServer = (ip: string, queryPort: number) =>
  invoke<LiveServer>('query_server', { ip, queryPort });

export const joinServer = (req: JoinRequest) => invoke<JoinResult>('join_server', { req });

export const openModPage = (workshopId: number) =>
  invoke<void>('open_mod_page', { workshopId });

export const openModPages = (workshopIds: number[]) =>
  invoke<number>('open_mod_pages', { workshopIds });

/** Subscribes to Workshop items through Steam's UGC API; Steam downloads them. */
export const subscribeMods = (workshopIds: number[]) =>
  invoke<SubscribeResult>('subscribe_mods', { workshopIds });

/** Steam's subscription and download state for Workshop items. */
export const modStatuses = (workshopIds: number[]) =>
  invoke<ModStatus[]>('mod_statuses', { workshopIds });

export const openFolder = (kind: FolderKind) => invoke<void>('open_folder', { kind });

/** Commands reject with a plain string from Rust; normalize anything else. */
export function errorMessage(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  try {
    return JSON.stringify(error);
  } catch {
    return 'Unknown error';
  }
}
