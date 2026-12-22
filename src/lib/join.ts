import type { EnvironmentInfo, Server } from '../types';

export interface JoinEligibility {
  allowed: boolean;
  /** Why joining is blocked, or null when allowed. */
  reason: string | null;
  /** Workshop ids of the server's mods that are not installed, in server order. */
  missingMods: number[];
}

export function installedModIds(env: EnvironmentInfo | null): Set<number> {
  return new Set(env?.installedMods.map((mod) => mod.id) ?? []);
}

/**
 * Mirrors the checks the Rust `join_server` command makes before it touches
 * symlinks or Steam, so the button is disabled for the same reasons it would fail.
 */
export function joinEligibility(
  server: Pick<Server, 'mods'>,
  env: EnvironmentInfo | null,
): JoinEligibility {
  if (!env) {
    return {
      allowed: false,
      reason: 'Still checking your Steam setup. Try again in a moment.',
      missingMods: [],
    };
  }

  const installed = installedModIds(env);
  const missingMods = [...new Set(server.mods.map((mod) => mod.steamWorkshopId))].filter(
    (id) => !installed.has(id),
  );

  if (!env.dayzDir) {
    return {
      allowed: false,
      reason:
        "DayZ isn't installed in any Steam library Zeleno can find. Install DayZ in Steam, or set a Steam folder in Settings, then re-scan.",
      missingMods,
    };
  }

  if (env.launcher === 'none') {
    return {
      allowed: false,
      reason:
        "Steam isn't available to launch the game. Install Steam (native or Flatpak), then re-scan in Settings.",
      missingMods,
    };
  }

  if (missingMods.length > 0) {
    const noun = missingMods.length === 1 ? 'mod is' : 'mods are';
    return {
      allowed: false,
      reason: `${missingMods.length} workshop ${noun} missing. Open each one in Steam, subscribe, wait for the download to finish, then re-scan.`,
      missingMods,
    };
  }

  return { allowed: true, reason: null, missingMods };
}
