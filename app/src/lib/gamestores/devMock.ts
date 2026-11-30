// DEV ONLY (VITE_FAKE_STORES=1 `npm run dev`): runs the desktop UI in a
// plain browser with Tauri's IPC mocked, the store commands answered by
// `FakeStores` and everything else by a small offline stand-in, so every
// GameStores state can be clicked through and screenshot without a backend.
// `main.ts` imports this only when the flag is set; a production build never
// contains it. `window.__gridFake` exposes the fake, its scenarios and the
// next Steam Test result. `?tv` in the address starts TV mode instead.
import { emit } from '@tauri-apps/api/event';
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import type { DownloadEntry, DriveInfo, GameSession, GameSummary, InstalledGame, RommCollection, RommCollectionKind, RommConnection, RommStatus, SteamTestResult, StoreCollectionsCode } from '../api';
import { FAKE_INSTALLERS, FakeStores, NOT_HANDLED, fakeCover, type FakeItchKey, type FakeItchLogin, type FakeScenario, type FakeSource } from './fakeApi';

const GB = 1024 ** 3;
const now = () => Math.floor(Date.now() / 1000);

const HUES = ['#7a4b9c', '#2f7a6b', '#a5552f', '#36588f', '#8f3650', '#5f7a2f'];

/** A collection's games, shaped like `list_games`'s. Ids 11 and 12 match the
 *  installed RomM rows below, so the merged grid shows Play on them. */
function fakeCollectionGames(name: string, count: number, jaguar = false): GameSummary[] {
  return Array.from({ length: count }, (_, i) => {
    const title = jaguar ? (i === 0 ? 'Cobalt Runner' : 'Tempest Yard') : i === 0 ? 'Velvet Static' : i === 1 ? 'Cinder Peaks' : `${name} ${i + 1}`;
    const cover = fakeCover(title, HUES[i % HUES.length]);
    return {
      id: jaguar ? 7000 + i : i === 0 ? 11 : i === 1 ? 12 : 5000 + i,
      name: title,
      // `?platforms` lists Super Nintendo as 1 and PlayStation 2 as 3; the
      // Atari Jaguar (99) is on no list and has no emulator.
      platform_id: jaguar ? 99 : i === 1 ? 1 : 3,
      path_cover_small: cover,
      path_cover_large: cover,
      screenshot_urls: [],
      fanart_urls: [],
      platform_display_name: jaguar ? 'Atari Jaguar' : i === 1 ? 'Super Nintendo Entertainment System' : 'PlayStation 2',
      genres: [],
      created_at: '',
      first_release_date: null,
      logo_url: '',
      fs_size_bytes: 0,
      largest_file_bytes: null,
    };
  });
}

function fakeCollection(id: number, kind: RommCollectionKind, name: string, count: number, extra: Partial<RommCollection> = {}): RommCollection {
  return {
    id,
    kind,
    name,
    description: '',
    rom_count: count,
    owner: 'player',
    is_public: false,
    is_favorite: false,
    filter_summary: '',
    covers: fakeCollectionGames(name, Math.min(count, 4)).map((g) => g.path_cover_small ?? ''),
    ...extra,
  };
}

const FAKE_COLLECTIONS: { own: RommCollection[]; public: RommCollection[] } = {
  own: [
    fakeCollection(1, 'handmade', 'Favourites', 6, { is_favorite: true }),
    fakeCollection(2, 'handmade', 'Couch co-op', 3, { description: 'Two pads, one sofa.' }),
    fakeCollection(3, 'handmade', 'Jaguar oddities', 2, {
      description: 'Odd Atari Jaguar games for a rainy day.',
      is_public: true,
      covers: fakeCollectionGames('Jaguar oddities', 2, true).map((g) => g.path_cover_small ?? ''),
    }),
    fakeCollection(1, 'smart', 'Short RPGs', 9, { filter_summary: 'Genre: RPG · HLTB under 10h' }),
    fakeCollection(2, 'smart', 'SNES classics', 0, { filter_summary: 'Platform is Super Nintendo · Rating 95 or higher', covers: [] }),
    fakeCollection(4, 'handmade', 'To play next', 0, { covers: [] }),
  ],
  public: [
    fakeCollection(7, 'handmade', 'Arcade night', 2, { owner: 'friend', is_public: true }),
    fakeCollection(8, 'handmade', 'Family night', 5, {
      owner: 'admin',
      is_public: true,
      description: 'Easy to pick up, fun for everyone.',
      covers: [fakeCover('Family night', '#b5603a')],
    }),
    fakeCollection(3, 'smart', 'Top rated', 5, { owner: 'admin', is_public: true, filter_summary: 'Rating 90 or higher' }),
  ],
};

const UI = {
  theme: 'dark',
  background_fade: 0.6,
  background_blur: 20,
  card_size_library: 'medium',
  card_size_server: 'medium', // kept in the config, unread (plan 0.3)
  card_labels: 'always',
  card_display: 'rows',
  tv_card_size: 'medium',
  tv_card_labels: 'always',
  hardware_acceleration: true,
  open_on: 'library',
  tv_prompts: 'match',
  tv_assignments: {},
  tv_welcomed: true,
  video_volume: 50,
};

function installedRow(title: string, source: 'gog' | 'epic' | 'amazon' | 'steam' | 'itch' | 'romm', storeId: string, platform: string, played: number): InstalledGame {
  return {
    title,
    platform,
    source,
    store_id: storeId,
    platform_slug: source === 'gog' ? 'gog' : source === 'epic' || source === 'amazon' ? 'win' : source === 'steam' ? 'steam' : source === 'itch' ? 'itch' : platform.toLowerCase(),
    rom_id: source === 'romm' ? Number(storeId) : null,
    rom_file_name: '',
    archive_path: '',
    extracted_path: '',
    extracted_dir: '',
    multi_file_game_dir: '',
    description: '',
    rating: '',
    genres: '',
    regions: '',
    languages: '',
    tags: '',
    revision: '',
    companies: '',
    first_release_date: '',
    filesize_bytes: 0,
    last_played_at: played,
  } as unknown as InstalledGame;
}

const DRIVE: DriveInfo = {
  key: '/run/media/player/T7',
  mount: '/run/media/player/T7',
  label: 'SAMSUNG T7',
  fs: 'exFAT',
  fat32: false,
  total_bytes: 1000 * GB,
  free_bytes: 230 * GB,
  read_only: false,
  status: 'ready',
  problem: '',
  pack: { name: 'Couch kit', os: ['linux'], game_count: 2, gridpack_bytes: 120 * GB, emulators: [], firmware: [], updated: '2026-11-12T10:00:00Z', rom_ids: [] },
} as unknown as DriveInfo;

export function installDevMock(): void {
  mockWindows('main');
  const tvMode = new URLSearchParams(window.location.search).has('tv');
  const fake = new FakeStores((event, payload) => {
    void emit(event, payload);
  });
  // TV mode installs silently only (the backend's `set_wizard_allowed(!tv_mode)`).
  fake.wizardAllowed = !tvMode;
  fake.bootJobs();
  fake.driveGames = [
    { key: 'gog:1006', name: 'Marrowind Keep', platform: 'linux', layout: 'installer', version: '1.2', size: 22 * GB, cover: fake.games[5].cover, installed: false, added: '2026-11-12', summary: '' },
    { key: 'gog:1007', name: 'Paper Lanterns', platform: 'linux', layout: 'installed', version: '1.1.0', size: 1.6 * GB, cover: fake.games[6].cover, installed: false, added: '2026-11-12', summary: '' },
  ];
  const rommRows: DownloadEntry[] = [];
  // Running games (a Steam game "runs" until stopped from the console: `__gridFake.endSession()`).
  const sessions: GameSession[] = [];
  const emitSessions = () => void emit('sessions-changed', { sessions: [...sessions], warning: null });
  const installed = (): InstalledGame[] => [
    ...fake
      .gamesOf('gog')
      .filter((g) => g.installed)
      .map((g, i) => installedRow(g.title, 'gog', g.store_id, 'GOG', i === 0 ? now() - 2 * 86400 : i === 1 ? now() - 86400 : now() - 21 * 86400)),
    // Starlight Courier was played 4 days ago, Vector Bloom never (the prototype's e1, e2).
    ...fake
      .gamesOf('epic')
      .filter((g) => g.installed)
      .map((g) => installedRow(g.title, 'epic', g.store_id, 'Epic Games', g.store_id === 'Starlight' ? now() - 4 * 86400 : 0)),
    // Fogline was played last month (the prototype's a1).
    ...fake
      .gamesOf('amazon')
      .filter((g) => g.installed)
      .map((g) => installedRow(g.title, 'amazon', g.store_id, 'Amazon Games', g.title === 'Fogline' ? now() - 30 * 86400 : 0)),
    // Moonlit Ferry was played today, Deep Field Radio a week ago, Old Brick Road never (the prototype's s1–s3).
    // Moss Lantern was played yesterday, Tin Moon Diner 5 days ago, Kiln & Kettle 2 weeks ago (the prototype's i1–i3).
    ...fake
      .gamesOf('itch')
      .filter((g) => g.installed)
      .map((g) =>
        installedRow(g.title, 'itch', g.store_id, 'itch.io', g.store_id === '48101' ? now() - 86400 : g.store_id === '48102' ? now() - 5 * 86400 : g.store_id === '48103' ? now() - 14 * 86400 : 0),
      ),
    ...fake
      .gamesOf('steam')
      .filter((g) => g.installed)
      .map((g) => installedRow(g.title, 'steam', g.store_id, 'Steam', g.title === 'Moonlit Ferry' ? now() - 3600 : g.title === 'Deep Field Radio' ? now() - 7 * 86400 : 0)),
    installedRow('Velvet Static', 'romm', '11', 'PlayStation', now() - 3600),
    installedRow('Cinder Peaks', 'romm', '12', 'Super Nintendo', 0),
  ];
  // RomM as a storefront (romm-storefront-plan 0.2): not connected, with
  // two RomM games installed, so the Library's RomM group shows Installed
  // with its `off` flag. `__gridFake.romm('unreachable')` (or 'expired',
  // 'connected', 'not_connected') switches the state for a screenshot.
  let rommStatus: RommStatus = {
    connection: 'not_connected',
    server_url: 'https://romm.example.test',
    username: 'player',
    auth_kind: 'token',
    last_error: '',
    installed_count: 2,
    in_rail: true,
    busy: false,
  };
  const setRomm = (connection: RommConnection, busy = false) => {
    rommStatus = { ...rommStatus, connection, busy, last_error: connection === 'unreachable' ? 'connection refused' : '' };
    void emit('romm-changed', rommStatus);
  };
  const handlers: Record<string, (args: Record<string, unknown>) => unknown> = {
    romm_status: () => rommStatus,
    romm_restore: () => rommStatus,
    // `?platforms` gives RomM a few platforms, long names among them, for
    // rail checks (connect with `__gridFake.romm('connected')`).
    list_platforms: () =>
      new URLSearchParams(window.location.search).has('platforms')
        ? [
            ['snes', 'Super Nintendo Entertainment System'],
            ['win', 'PC Fangames & Ports'],
            ['ps2', 'PlayStation 2'],
            ['gb', 'Game Boy'],
            ['tg16', 'TurboGrafx-16 / PC Engine CD-ROM²'],
            ['neo-geo-pocket-color', 'Neo Geo Pocket Color'],
          ].map(([slug, name], i) => ({ id: i + 1, name, slug, rom_count: 10 + i, custom_name: null, display_name: name }))
        : [],
    list_games: () => [],
    // RomM collections (connect with `__gridFake.romm('connected')`): yours
    // (Favourites, handmade, smart, your own public one, empty ones) and
    // other people's public ones (one with its own cover, one smart).
    romm_collections: () =>
      rommStatus.connection === 'connected'
        ? { state: 'ok', ...FAKE_COLLECTIONS }
        : { state: 'not_connected', own: [], public: [] },
    romm_collection_games: (args) => {
      const all = [...FAKE_COLLECTIONS.own, ...FAKE_COLLECTIONS.public];
      const c = all.find((x) => x.kind === args.kind && x.id === Number(args.id));
      if (rommStatus.connection !== 'connected') throw new Error('not connected');
      return c ? fakeCollectionGames(c.name, c.rom_count, c.name === 'Jaguar oddities') : [];
    },
    romm_platform_covers: (args) =>
      (args.platformIds as number[]).map((id) => ({
        platform_id: id,
        covers: Array.from({ length: id % 5 }, (_, i) => fakeCover(`P${id}·${i + 1}`, HUES[(id + i) % HUES.length])),
      })),
    get_ui_mode: () => ({ mode: tvMode ? 'tv' : 'desktop', started_with_tv: tvMode, fullscreen: false }),
    setup_status: () => ({ needed: false }),
    // `?welcome` opens the first-run welcome (its store rows, itch.io's card in place).
    welcome_status: () => ({ needed: new URLSearchParams(window.location.search).has('welcome') }),
    clipboard_has_text: () => false,
    list_pads: () => [],
    list_sessions: () => ({ sessions: [...sessions], warning: null }),
    stop_game: (args) => {
      const i = sessions.findIndex((x) => x.id === Number(args.sessionId));
      if (i >= 0) sessions.splice(i, 1);
      emitSessions();
      return null;
    },
    get_ui_settings: () => UI,
    // `?many=200` adds that many filler RomM rows, for long-list checks.
    list_installed: () => [
      ...installed(),
      ...Array.from({ length: Number(new URLSearchParams(window.location.search).get('many') ?? 0) }, (_, i) =>
        installedRow(`Filler Game ${String(i + 1).padStart(3, '0')}`, 'romm', String(90000 + i), 'SNES', 0),
      ),
    ],
    list_downloads: () => ({ entries: [...fake.entries, ...rommRows].reverse() }),
    list_updates: () => [],
    list_compat_tools: () => ({ tools: [{ name: 'GE-Proton10-17', kind: 'proton', path: '/x', source: 'managed' }], default_tool: 'GE-Proton10-17', umu_run: { source: 'system', path: '/usr/bin/umu-run', release_tag: '', source_id: '' } }),
    list_drives: () => ({ connected: [DRIVE], remembered: [] }),
    drive_games: () => [],
    library_move_status: () => ({ phase: null, running: false, old_root: '', new_root: '', resumed: false, error: null }),
    library_unreachable_status: () => ({ status: 'reachable' }),
    python_import_notice: () => null,
    layout_migration_notice: () => null,
    get_launch_defaults: () => ({ default_emulators: {}, retroarch_cores: {}, launch_args: '' }),
    get_backup_settings: () => ({ include_firmware: true }),
    app_update_status: () => null,
    // The fake's covers are inline SVGs: "cached" as themselves.
    ensure_image: (args) => String(args.url ?? ''),
  };
  mockIPC(
    (cmd, payload) => {
      const args = (payload ?? {}) as Record<string, unknown>;
      const answer = fake.handle(cmd, args);
      if (answer !== NOT_HANDLED) return answer;
      if (cmd === 'launch_game_key') {
        const key = String(args.key);
        if (fake.cloud[key]?.state === 'conflict') {
          throw { code: 'store_cloud_conflict', message: 'These saves changed in two places' };
        }
        if (key.startsWith('steam:') && fake.statuses.steam.steam?.client_path === '') throw { code: 'store', message: 'Steam isn’t installed. Install Steam, then try again.' };
        const s: GameSession = { id: sessions.length + 1, key, rom_id: null, title: fake.games.find((g) => g.key === key)?.title ?? '', emulator_name: key.startsWith('steam:') ? 'Steam' : '', started_at: now(), pid: key.startsWith('steam:') ? 0 : 1 };
        sessions.push(s);
        emitSessions();
        return s;
      }
      if (cmd === 'cancel_install' || cmd === 'dismiss_download' || cmd === 'retry_install') {
        const id = Number(args.entryId);
        const e = fake.entries.find((x) => x.id === id);
        if (e && cmd === 'cancel_install') e.status = 'cancelled';
        if (e && cmd === 'retry_install') e.status = 'queued';
        if (cmd === 'dismiss_download') {
          fake.entries = fake.entries.filter((x) => x.id !== id);
          rommRows.splice(0, rommRows.length, ...rommRows.filter((x) => x.id !== id));
        }
        fake.emitDownloads();
        return null;
      }
      const h = handlers[cmd];
      return h ? h(args) : null;
    },
    { shouldMockEvents: true },
  );
  // The ItchStore prototype's boot (`itBoot`): a Paper Fox Run install queued
  // behind the running GOG install, and a finished Moss Lantern update.
  const pf = fake.games.find((g) => g.key === 'itch:48104');
  const ml = fake.games.find((g) => g.key === 'itch:48101');
  if (pf && ml) {
    void fake.handle('store_install', { request: { key: pf.key, platform: 'linux', language: '', dlc_ids: [], install_dir: '', compat_tool: '', upload_id: '710401' } });
    fake.entries.push({ ...fake.entries[fake.entries.length - 1], id: 8999, kind: 'store_update', title: ml.title, source_id: ml.key, status: 'completed', total_bytes: ml.download_bytes, downloaded_bytes: ml.download_bytes });
  }
  setInterval(() => fake.tick(), 700);
  // RomM installer-archive rows for the Downloads states.
  rommRows.push(
    fake.rommInstallerRow('Grey Meridian', 'Windows', 'installer_silent', 0.4),
    fake.failedInstallerRow('Iron Lullaby', 'Windows', { code: 'installer_unrecognised', base_title: '', base_gog_id: '', kept: false, reason: '' },
      'Its archive holds an installer GRID doesn’t recognise (setup.exe has no GOG game info). The download was removed.'),
    fake.failedInstallerRow('Low Tide Radio', 'Windows', { code: 'installer_dlc_base_missing', base_title: 'Pale Summit', base_gog_id: '', kept: false, reason: '' }, ''),
  );
  const origEmit = fake.emitDownloads.bind(fake);
  fake.emitDownloads = () => {
    void emit('downloads-changed', { entries: [...fake.entries, ...rommRows].reverse() });
    void origEmit;
  };
  (window as unknown as { __gridFake: unknown }).__gridFake = {
    fake,
    scenario: (s: FakeScenario, source: FakeSource = 'gog') => fake.scenario(s, source),
    nextSteamTest: (r: SteamTestResult) => (fake.nextSteamTest = r),
    // itch.io (the ItchStore prototype's dashed selects): what the next
    // Sign in with itch.io and the next pasted key do, and "finish in the
    // browser" while the card waits.
    nextItchLogin: (r: FakeItchLogin) => (fake.nextItchLogin = r),
    nextItchKey: (r: FakeItchKey) => (fake.nextItchKey = r),
    itchFinish: () => fake.itchFinish(),
    // itch.io collections show only after an API-key sign-in:
    // `__gridFake.itchSignedInWith('api_key')` switches the signed-in way
    // ('browser' gives `needs_api_key`).
    itchSignedInWith: (via: 'browser' | 'api_key') => {
      const status = fake.statuses.itch;
      status.itch = { signed_in_with: via, hidden: status.itch?.hidden ?? { browser: 0, macos_only: 0, not_game: 0 } };
      fake.changed();
    },
    // Steam and GOG collections (`store_collections`): make the next ones
    // refuse (`collectionsFail('steam', 'unreadable')`, `null` to clear), or
    // take Steam's userdata folder away (`not_found`).
    collectionsFail: (source: 'steam' | 'gog', code: StoreCollectionsCode | null) => {
      if (code) fake.collectionsFailure[source] = code;
      else delete fake.collectionsFailure[source];
      fake.changed();
    },
    steamUserdataMissing: (missing: boolean) => {
      fake.steamUserdataMissing = missing;
      fake.changed();
    },
    romm: setRomm,
    endSession: () => {
      sessions.splice(0, sessions.length);
      emitSessions();
    },
    installers: FAKE_INSTALLERS.map((f) => f.path),
  };
}
