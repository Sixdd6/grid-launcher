import { describe, expect, it } from 'vitest';
import type { RommCollection } from '../api';
import { emptyRommCols, type RommColsState } from './collections';
import { drawnRommRows, isRommRailKey, rommConnecting, rommFlag, rommLive, rommPlatformRows, rommRailGroup, rommSelectionFallback, type RommRailExtras } from './rail';
import { installed, platform, rommStatus } from './fixtures.test-util';

const servers = [
  platform({ id: 1, slug: 'snes', display_name: 'Super Nintendo Entertainment System', rom_count: 4 }),
  platform({ id: 2, slug: 'n64', name: 'Nintendo 64', display_name: 'Nintendo 64', rom_count: 2 }),
  platform({ id: 3, slug: 'gb', name: 'Game Boy', display_name: 'Game Boy', rom_count: 0 }),
  platform({ id: 4, slug: 'emulators', name: 'Emulators', display_name: 'Emulators', rom_count: 3 }),
];
const rows = [
  installed({ title: 'Chrono Trigger', rom_id: 42 }),
  installed({ title: 'Saturn Bomberman', platform: 'Sega Saturn', platform_slug: 'saturn', rom_id: null }),
  installed({ title: 'RetroArch', platform: 'Emulators', platform_slug: '' }),
  installed({ title: 'Witcher', platform: 'PC (Windows)', platform_slug: 'win', source: 'gog', rom_id: null }),
];

const keys = (g: ReturnType<typeof rommRailGroup>) => g?.rows.map((r) => r.key);

describe('rommRailGroup', () => {
  it('connected: Installed, Platforms with the platform rows by label nested under it, Collections (no Discover row, 2026-11-17)', () => {
    const g = rommRailGroup(rommStatus(), servers, rows);
    expect(g?.heading).toBe('ROMM');
    expect(g?.flag).toBeNull();
    expect(keys(g)).toEqual(['romm:installed', 'romm:platforms', 'platform:n64', 'platform:saturn', 'platform:snes', 'romm:collections']);
    expect(g?.rows.filter((r) => r.parent === 'platforms').map((r) => r.key)).toEqual(['platform:n64', 'platform:saturn', 'platform:snes']);
    // Installed counts RomM rows only, not the Emulators shelf or store rows.
    expect(g?.rows[0]).toMatchObject({ label: 'Installed', count: 2, testId: 'library-rail-romm-installed', countTestId: 'library-rail-count-romm-installed' });
    expect(g?.rows.some((r) => r.kind === 'discover')).toBe(false);
  });

  it('counts RomM games only on platform rows (decision 14)', () => {
    const g = rommRailGroup(rommStatus(), servers, rows);
    const snes = g?.rows.find((r) => r.key === 'platform:snes');
    const saturn = g?.rows.find((r) => r.key === 'platform:saturn');
    expect(snes).toMatchObject({ count: 4, label: 'Super Nintendo Entertainment System', testId: 'library-rail-platform-snes' });
    expect(snes?.platform?.id).toBe(1);
    expect(saturn).toMatchObject({ count: 0, label: 'Sega Saturn', platform: null });
  });

  it('connected while the platform list loads: Installed only', () => {
    expect(keys(rommRailGroup(rommStatus(), null, rows))).toEqual(['romm:installed']);
  });

  it('connecting at startup counts as live: Installed, with a spinner flag', () => {
    const status = rommStatus({ connection: 'not_connected', busy: true });
    const g = rommRailGroup(status, null, []);
    expect(keys(g)).toEqual(['romm:installed']);
    expect(g?.flag).toEqual({ text: 'busy', title: 'Connecting to RomM' });
  });

  it.each([
    ['not_connected', { text: 'off', title: 'Not connected' }],
    ['unreachable', { text: '!', title: "Can't reach RomM" }],
    ['expired', { text: '!', title: 'RomM sign-in expired' }],
  ] as const)('%s: Installed only, with its flag', (connection, flag) => {
    const g = rommRailGroup(rommStatus({ connection }), servers, rows);
    expect(keys(g)).toEqual(['romm:installed']);
    expect(g?.flag).toEqual(flag);
  });

  it('no group when not connected and nothing RomM is installed (in_rail false)', () => {
    const status = rommStatus({ connection: 'not_connected', in_rail: false, server_url: '' });
    expect(rommRailGroup(status, null, [rows[2], rows[3]])).toBeNull();
    expect(rommRailGroup({ ...status, server_url: 'https://romm.home.lan' }, null, [])).toBeNull();
  });

  it('unreachable keeps the group even with nothing installed', () => {
    expect(keys(rommRailGroup(rommStatus({ connection: 'unreachable' }), null, []))).toEqual(['romm:installed']);
  });
});

describe('rommPlatformRows', () => {
  it('drops empty server platforms and the Emulators shelf, adds installed-only platforms', () => {
    expect(rommPlatformRows(servers, rows).map((r) => r.slug)).toEqual(['n64', 'saturn', 'snes']);
  });
  it('keeps both of two server platforms on one slug, each with its own row', () => {
    const two = [
      platform({ id: 1, slug: 'win', name: 'Windows', display_name: 'Windows' }),
      platform({ id: 3, slug: 'win', name: 'Windows', custom_name: 'PC Fangames & Ports', display_name: 'PC Fangames & Ports' }),
    ];
    const got = rommPlatformRows(two, []);
    expect(got.map((r) => [r.testId, r.platform?.id])).toEqual([
      ['library-rail-platform-win-3', 3],
      ['library-rail-platform-win', 1],
    ]);
  });
});

describe('connecting and live', () => {
  it('connecting needs a stored server, a probe and not connected yet', () => {
    expect(rommConnecting(rommStatus({ connection: 'not_connected', busy: true }))).toBe(true);
    expect(rommConnecting(rommStatus({ connection: 'not_connected', busy: true, server_url: '' }))).toBe(false);
    expect(rommConnecting(rommStatus({ connection: 'unreachable', busy: true }))).toBe(false);
    expect(rommLive(rommStatus())).toBe(true);
    expect(rommLive(rommStatus({ connection: 'expired' }))).toBe(false);
  });
  it('a reconnect from Can\'t reach keeps the ! flag', () => {
    expect(rommFlag(rommStatus({ connection: 'unreachable', busy: true }))?.text).toBe('!');
  });
});

describe('rommSelectionFallback', () => {
  const connected = rommRailGroup(rommStatus(), servers, rows);
  const off = rommRailGroup(rommStatus({ connection: 'not_connected' }), null, rows);
  it('keeps a key that still exists, and non-RomM keys', () => {
    expect(rommSelectionFallback('platform:snes', connected)).toBe('platform:snes');
    expect(rommSelectionFallback('all', null)).toBe('all');
    expect(rommSelectionFallback('store:gog:installed', off)).toBe('store:gog:installed');
  });
  it('falls back to Installed when Discover or a platform disappears', () => {
    expect(rommSelectionFallback('romm:discover', off)).toBe('romm:installed');
    // Discover is removed for now (2026-11-17): a remembered selection of it
    // lands on Installed while connected too.
    expect(rommSelectionFallback('romm:discover', connected)).toBe('romm:installed');
    expect(rommSelectionFallback('platform:snes', off)).toBe('romm:installed');
  });
  it('falls back to All games when the group is gone', () => {
    expect(rommSelectionFallback('romm:installed', null)).toBe('all');
    expect(rommSelectionFallback('romm:discover', null)).toBe('all');
  });
});

describe('Platforms and Collections rows (2026-11-30)', () => {
  const col = (o: Partial<RommCollection>): RommCollection => ({
    id: 1, kind: 'handmade', name: 'Favourites', description: '', rom_count: 3, owner: 'player', is_public: false,
    is_favorite: false, filter_summary: '', covers: [], ...o,
  });
  const cols = (o: Partial<RommColsState> = {}): RommColsState => ({
    ...emptyRommCols(),
    phase: 'ok',
    own: [col({ is_favorite: true }), col({ id: 2, kind: 'smart', name: 'Top', filter_summary: 'Rating 90+' })],
    public: [col({ id: 7, name: 'Family night', owner: 'admin', is_public: true })],
    ...o,
  });
  const extras = (o: Partial<RommRailExtras> = {}): RommRailExtras => ({
    collections: cols(), platformsOpen: true, collectionsOpen: true, selected: '', ...o,
  });

  it("lists yours, then the Public caption, then other people's, with marks and the owner tooltip", () => {
    const g = rommRailGroup(rommStatus(), servers, rows, null, extras());
    const nested = g!.rows.filter((r) => r.parent === 'collections');
    expect(nested.map((r) => r.key)).toEqual(['romm:collection:handmade:1', 'romm:collection:smart:2', 'romm:collection:handmade:7']);
    expect(nested.map((r) => r.separator ?? null)).toEqual([null, null, { line: true }]);
    expect(nested[0].marks).toEqual({ star: true, smart: false });
    expect(nested[1].marks).toEqual({ star: false, smart: true });
    expect(nested[2].title).toBe('Family night · by admin');
    expect(nested[2].testId).toBe('library-rail-romm-collection-handmade-7');
    const head = g!.rows.find((r) => r.kind === 'collections');
    expect(head).toMatchObject({ count: 3, countKind: 'number', fold: { open: true }, holds: null });
    expect(g!.rows.find((r) => r.kind === 'platforms')).toMatchObject({ count: 3, label: 'Platforms', testId: 'library-rail-romm-platforms' });
  });

  it('only public ones: the caption without its hairline', () => {
    const g = rommRailGroup(rommStatus(), servers, rows, null, extras({ collections: cols({ own: [] }) }));
    expect(g!.rows.find((r) => r.parent === 'collections')?.separator).toEqual({ line: false });
  });

  it("loading: a spinner, no chevron, no nested rows; can't load: !; none: 0 and no chevron", () => {
    const loading = rommRailGroup(rommStatus(), servers, rows, null, extras({ collections: { ...emptyRommCols(), phase: 'loading' } }));
    expect(loading!.rows.find((r) => r.kind === 'collections')).toMatchObject({ countKind: 'loading', count: null, fold: 'none' });
    expect(loading!.rows.some((r) => r.parent === 'collections')).toBe(false);
    const failed = rommRailGroup(rommStatus(), servers, rows, null, extras({ collections: { ...emptyRommCols(), phase: 'error' } }));
    expect(failed!.rows.find((r) => r.kind === 'collections')).toMatchObject({ countKind: 'attention', fold: 'none' });
    const none = rommRailGroup(rommStatus(), servers, rows, null, extras({ collections: cols({ own: [], public: [] }) }));
    expect(none!.rows.find((r) => r.kind === 'collections')).toMatchObject({ count: 0, fold: 'none' });
  });

  it('folded while one of its views is open: the row holds it', () => {
    const p = rommRailGroup(rommStatus(), servers, rows, null, extras({ platformsOpen: false, selected: 'platform:n64' }));
    expect(p!.rows.find((r) => r.kind === 'platforms')).toMatchObject({ holds: 'Showing Platforms › Nintendo 64', held: 'Nintendo 64', fold: { open: false } });
    const c = rommRailGroup(rommStatus(), servers, rows, null, extras({ collectionsOpen: false, selected: 'romm:collection:handmade:7' }));
    expect(c!.rows.find((r) => r.kind === 'collections')).toMatchObject({ holds: 'Showing Collections › Family night' });
    // Folded rows keep their nested rows (the selection stays on one) but don't draw them.
    expect(drawnRommRows(c!.rows).some((r) => r.parent === 'collections')).toBe(false);
    expect(drawnRommRows(p!.rows).some((r) => r.parent === 'platforms')).toBe(false);
    expect(drawnRommRows(c!.rows).some((r) => r.parent === 'platforms')).toBe(true);
  });

  it('not connected: no Platforms or Collections row; their keys fall back to Installed', () => {
    const off = rommRailGroup(rommStatus({ connection: 'unreachable' }), servers, rows, null, extras());
    expect(keys(off)).toEqual(['romm:installed']);
    expect(rommSelectionFallback('romm:platforms', off)).toBe('romm:installed');
    expect(rommSelectionFallback('romm:collections', off)).toBe('romm:installed');
    expect(rommSelectionFallback('romm:collection:handmade:1', off)).toBe('romm:installed');
  });

  it('a collection that went away falls back to the overview; one still loading waits', () => {
    const gone = rommRailGroup(rommStatus(), servers, rows, null, extras());
    expect(rommSelectionFallback('romm:collection:handmade:99', gone)).toBe('romm:collections');
    const loading = rommRailGroup(rommStatus(), servers, rows, null, extras({ collections: { ...emptyRommCols(), phase: 'loading' } }));
    expect(rommSelectionFallback('romm:collection:handmade:1', loading)).toBe('romm:collection:handmade:1');
    expect(isRommRailKey('romm:collection:smart:2')).toBe(true);
    expect(isRommRailKey('romm:platforms')).toBe(true);
  });
});
