import { describe, expect, it } from 'vitest';
import type { EnvironmentInfo, Server } from '../types';
import { joinEligibility } from './join';

function env(overrides: Partial<EnvironmentInfo> = {}): EnvironmentInfo {
  return {
    steamRoots: ['/home/player/.local/share/Steam'],
    libraries: [],
    dayzDir: '/home/player/.local/share/Steam/steamapps/common/DayZ',
    workshopDir: '/home/player/.local/share/Steam/steamapps/workshop/content/221100',
    launcher: 'native',
    steamBinary: '/usr/bin/steam',
    protonVersions: ['Proton 9.0'],
    installedMods: [
      { id: 1559212036, name: 'CF', path: '/x/1559212036' },
      { id: 1646187754, name: 'Code Lock', path: '/x/1646187754' },
    ],
    diagnostics: [],
    configPath: '/home/player/.config/zeleno/settings.json',
    cachePath: '/home/player/.cache/zeleno/servers.json',
    ...overrides,
  };
}

const mods = (...ids: number[]) => ids.map((steamWorkshopId) => ({ name: `Mod ${steamWorkshopId}`, steamWorkshopId }));

describe('joinEligibility', () => {
  it('allows vanilla servers when DayZ and Steam are present', () => {
    expect(joinEligibility({ mods: [] }, env())).toEqual({ allowed: true, reason: null, missingMods: [] });
  });

  it('allows modded servers when every mod is installed', () => {
    const result = joinEligibility({ mods: mods(1559212036, 1646187754) }, env());
    expect(result.allowed).toBe(true);
    expect(result.missingMods).toEqual([]);
  });

  it('blocks modded servers and lists missing mods', () => {
    const result = joinEligibility({ mods: mods(1559212036, 111, 222) }, env());
    expect(result.allowed).toBe(false);
    expect(result.missingMods).toEqual([111, 222]);
    expect(result.reason).toContain('2 workshop mods');
  });

  it('treats every mod as missing when there is no workshop folder', () => {
    const result = joinEligibility({ mods: mods(1559212036) }, env({ workshopDir: null, installedMods: [] }));
    expect(result.allowed).toBe(false);
    expect(result.missingMods).toEqual([1559212036]);
  });

  it('blocks when DayZ is not installed', () => {
    const result = joinEligibility({ mods: [] }, env({ dayzDir: null }));
    expect(result.allowed).toBe(false);
    expect(result.reason).toContain("DayZ isn't installed");
  });

  it('blocks when there is no Steam launcher', () => {
    const result = joinEligibility({ mods: [] }, env({ launcher: 'none' }));
    expect(result.allowed).toBe(false);
    expect(result.reason).toContain('Steam');
  });

  it('explains that the environment is still loading', () => {
    const result = joinEligibility({ mods: [] }, null);
    expect(result.allowed).toBe(false);
    expect(result.reason).not.toBeNull();
  });

  it('treats a joined server as having no missing mods', () => {
    const result = joinEligibility({ mods: mods(1559212036) } as Pick<Server, 'mods'>, env({ installedMods: [{ id: 1559212036, name: null, path: '/x' }] }));
    expect(result.allowed).toBe(true);
  });
});
