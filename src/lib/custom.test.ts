import { describe, expect, it } from 'vitest';
import {
  buildCustomServer,
  customDisplayName,
  customServerId,
  customToServer,
  defaultQueryPort,
  formatAddress,
  parseAddress,
  parseModIds,
  type CustomServerDraft,
} from './custom';

function draft(overrides: Partial<CustomServerDraft> = {}): CustomServerDraft {
  return { address: '203.0.113.10:2302', name: '', queryPort: '', mods: '', ...overrides };
}

describe('parseAddress', () => {
  it('parses IPv4 and hostnames with a game port', () => {
    expect(parseAddress(' 203.0.113.10:2302 ')).toEqual({ ok: true, ip: '203.0.113.10', gamePort: 2302 });
    expect(parseAddress('dayz.example.org:2402')).toEqual({
      ok: true,
      ip: 'dayz.example.org',
      gamePort: 2402,
    });
  });

  it('parses bracketed IPv6 addresses', () => {
    expect(parseAddress('[2001:db8::1]:2302')).toEqual({ ok: true, ip: '2001:db8::1', gamePort: 2302 });
  });

  it('rejects missing or bad ports', () => {
    expect(parseAddress('203.0.113.10')).toMatchObject({ ok: false });
    expect(parseAddress('203.0.113.10:0')).toMatchObject({ ok: false });
    expect(parseAddress('203.0.113.10:65536')).toMatchObject({ ok: false });
    expect(parseAddress('203.0.113.10:abc')).toMatchObject({ ok: false });
    expect(parseAddress('')).toMatchObject({ ok: false });
  });

  it('rejects unsafe hosts and unbracketed IPv6', () => {
    for (const bad of ['a;b:2302', '203.0.113.10:2302:1', '2001:db8::1:2302', '-bad.host:2302', 'a..b:2302', 'https://x.y:2302']) {
      expect(parseAddress(bad), bad).toMatchObject({ ok: false });
    }
  });

  it('explains when a server name was typed instead of an address', () => {
    const result = parseAddress('My DayZ Server');
    expect(result).toMatchObject({ ok: false });
    if (!result.ok) expect(result.error).toContain('looks like a server name');
  });
});

describe('parseModIds', () => {
  it('splits on commas, spaces and semicolons and dedupes in order', () => {
    expect(parseModIds('1559212036, 1564026768; 1559212036  1832448183')).toEqual({
      ok: true,
      ids: [1559212036, 1564026768, 1832448183],
    });
    expect(parseModIds('  ')).toEqual({ ok: true, ids: [] });
  });

  it('extracts the id from Steam Workshop links', () => {
    expect(
      parseModIds('https://steamcommunity.com/sharedfiles/filedetails/?id=1559212036&searchtext=CF'),
    ).toEqual({ ok: true, ids: [1559212036] });
  });

  it('rejects non-numeric, zero and out-of-range ids', () => {
    expect(parseModIds('1559212036, abc')).toMatchObject({ ok: false });
    expect(parseModIds('0')).toMatchObject({ ok: false });
    expect(parseModIds('4294967296')).toMatchObject({ ok: false });
    expect(parseModIds('https://example.com/')).toMatchObject({ ok: false });
  });

  it('caps the number of mods', () => {
    const many = Array.from({ length: 257 }, (_, i) => String(i + 1)).join(',');
    expect(parseModIds(many)).toMatchObject({ ok: false });
  });
});

describe('private server model helpers', () => {
  it('defaults the query port to game port + 1 without overflowing', () => {
    expect(defaultQueryPort(2302)).toBe(2303);
    expect(defaultQueryPort(65535)).toBe(65535);
  });

  it('formats IPv4 and IPv6 addresses for display and editing', () => {
    expect(formatAddress('203.0.113.10', 2302)).toBe('203.0.113.10:2302');
    expect(formatAddress('2001:db8::1', 2302)).toBe('[2001:db8::1]:2302');
  });

  it('builds a normalized private server with default name and query port', () => {
    const result = buildCustomServer(draft({ name: '  My   Server  ', mods: '1559212036' }));
    expect(result).toEqual({
      ok: true,
      value: {
        name: 'My Server',
        ip: '203.0.113.10',
        gamePort: 2302,
        queryPort: null,
        mods: [{ name: 'Workshop #1559212036', steamWorkshopId: 1559212036 }],
      },
    });

    const unnamed = buildCustomServer(draft({ queryPort: '27016' }));
    expect(unnamed).toMatchObject({ ok: true, value: { name: 'Private server', queryPort: 27016 } });
  });

  it('reports which field is wrong', () => {
    expect(buildCustomServer(draft({ address: 'nope' }))).toMatchObject({ ok: false, field: 'address' });
    expect(buildCustomServer(draft({ queryPort: '99999' }))).toMatchObject({ ok: false, field: 'queryPort' });
    expect(buildCustomServer(draft({ mods: 'abc' }))).toMatchObject({ ok: false, field: 'mods' });
    expect(buildCustomServer(draft({ name: 'x'.repeat(81) }))).toMatchObject({ ok: false, field: 'name' });
  });

  it('converts to a list Server with a stable, collision-free id', () => {
    const built = buildCustomServer(draft({ mods: '1559212036' }));
    if (!built.ok) throw new Error('expected valid draft');
    const server = customToServer(built.value);
    expect(server.id).toBe('custom:203.0.113.10:2302');
    expect(server.id).toBe(customServerId('203.0.113.10', 2302));
    expect(customServerId('EXAMPLE.org', 2302)).toBe('custom:example.org:2302');
    expect(server.queryPort).toBe(2303);
    expect(server.map).toBe('');
    expect(server.mods).toHaveLength(1);
  });

  it('shows the live server name only while a private server keeps the default label', () => {
    const unnamed = { name: 'Private server', ip: '203.0.113.10', gamePort: 2302, queryPort: null, mods: [] };
    expect(customDisplayName(unnamed, '  My Night Server ')).toBe('My Night Server');
    expect(customDisplayName(unnamed, '')).toBe('Private server');
    expect(customDisplayName({ ...unnamed, name: 'Friday nights' }, 'Something else')).toBe('Friday nights');
  });
});
