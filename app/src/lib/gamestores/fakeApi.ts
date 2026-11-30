// A fake of the store commands and events, with the GameStores prototype's
// GOG, Epic Games, Amazon Games and Steam data (`stores.js` g1–g8, e1–e6,
// a1–a3 and s1–s7) and the ItchStore prototype's itch.io data (`itch.js`
// i1–i7, their builds, the hidden entries and the sign-in outcomes;
// placeholder titles only; fake markers, never a real
// account, key or token). Used by the vitest
// suites and, behind the dev-only VITE_FAKE_STORES flag (`devMock.ts`), to
// click through every state in a browser. It answers
// `invoke(cmd, args)` calls by command name and emits events through the
// `emit` it is given; it never touches the network or the disk.
import type {
  DownloadEntry,
  DownloadKind,
  DriveStoreGame,
  InstallerInspection,
  ItchCollectionGames,
  ItchCollections,
  ItchCollectionsCode,
  ItchLoginCode,
  JobFailure,
  StoreCollection,
  StoreCollections,
  StoreCollectionsCode,
  JobPhase,
  StoreBackupPlan,
  StoreCloudState,
  StoreGame,
  StoreGameSettings,
  StoreInstallOptions,
  StoreInstallRequest,
  StoreLibrary,
  StoreNotice,
  StoreStatus,
  SteamTestResult,
} from '../api';

const GB = 1024 ** 3;
const MB = 1024 ** 2;
const NOW = () => Math.floor(Date.now() / 1000);

/** A fake username: never a real account. */
export const FAKE_USERNAME = 'sam_plays';
/** The fake Epic Games account (the prototype's "Signed in as SamPlays"). */
export const FAKE_EPIC_USERNAME = 'SamPlays';

/** The fake Amazon Games account (the prototype's "Signed in as sam.plays"). */
export const FAKE_AMAZON_USERNAME = 'sam.plays';

/** The fake Steam account (the prototype's SamPlays and couchguest, fake SteamID64s). */
export const FAKE_STEAM_PERSONA = 'SamPlays';
export const FAKE_STEAM_ID = '76561198000000001';
export const FAKE_STEAM_GUEST_ID = '76561198000000002';
/** The only key the fake treats as good: the fixture marker, never a real key. */
export const FAKE_STEAM_KEY = 'FAKE-STEAM-KEY-not-real';
export const FAKE_STEAM_CLIENT = '/usr/bin/steam';
export const FAKE_STEAM_NOT_INSTALLED = 'Steam isn’t installed. Install Steam, then try again.';

/** The stores the fake answers for, in the rail's order. */
export type FakeSource = 'gog' | 'epic' | 'amazon' | 'steam' | 'itch';
export const FAKE_SOURCES: readonly FakeSource[] = ['amazon', 'epic', 'gog', 'itch', 'steam'];

function asFakeSource(src: string | undefined | null): FakeSource {
  return src === 'epic' || src === 'amazon' || src === 'steam' || src === 'itch' ? src : 'gog';
}

/** itch.io's account in the fake (the prototype's `sam-plays`). */
export const FAKE_ITCH_USERNAME = 'sam-plays';
/** The fake's pasted itch.io key that itch.io "accepts" (a fixture marker, never a real key). */
export const FAKE_ITCH_KEY = 'FAKE-STORE-TOKEN-not-real';

/** A refused itch.io sign-in command, as the backend rejects it (`{code, message}`, an `ItchLoginError`). */
function itchRefusal(code: ItchLoginCode, message: string): Error & { code: ItchLoginCode } {
  return Object.assign(new Error(message), { code });
}

/** What the next Sign in with itch.io does (the prototype's "Prototype: next sign-in"). */
export type FakeItchLogin = 'ok' | 'port' | 'denied' | 'timeout' | 'net' | 'toolfail';
/** What the next pasted key does (the prototype's "Prototype: next key"). */
export type FakeItchKey = 'ok' | 'bad' | 'net';

/** One itch.io build (an itch.io "upload"). */
type FakeUpload = { id: string; file: string; label?: string; platform: 'linux' | 'windows'; version: string; gb: number; setup?: boolean; nosilent?: boolean };

/** The prototype's builds per game (`itch.js` `ups`): soundtracks and macOS builds are never listed. */
export const FAKE_ITCH_UPLOADS: Record<string, FakeUpload[]> = {
  '48101': [
    { id: '710101', file: 'moss-lantern-linux.zip', platform: 'linux', version: '1.4.2', gb: 0.42 },
    { id: '710102', file: 'moss-lantern-win.zip', platform: 'windows', version: '1.4.2', gb: 0.44 },
  ],
  '48102': [{ id: '710201', file: 'TinMoonDiner-Setup-0.9.exe', platform: 'windows', version: '0.9', gb: 0.95, setup: true }],
  '48103': [{ id: '710301', file: 'kiln-and-kettle-linux.tar.gz', platform: 'linux', version: '1.1', gb: 0.23 }],
  '48104': [
    { id: '710401', file: 'paper-fox-run-linux.zip', platform: 'linux', version: '1.2', gb: 0.18 },
    { id: '710402', file: 'paper-fox-run-linux-32bit.zip', label: 'Linux build (32-bit)', platform: 'linux', version: '1.2', gb: 0.17 },
    { id: '710403', file: 'PaperFoxRun-win64.zip', platform: 'windows', version: '1.2', gb: 0.2 },
  ],
  '48105': [{ id: '710501', file: 'Glasswing-Windows.zip', platform: 'windows', version: '2.0.3', gb: 1.6 }],
  '48106': [{ id: '710601', file: 'SaltmarshRadio_Setup.exe', platform: 'windows', version: '1.3', gb: 0.7, setup: true, nosilent: true }],
  '48201': [{ id: '720101', file: 'pebble-post-linux.zip', platform: 'linux', version: '0.3', gb: 0.09 }],
  '48107': [
    { id: '710701', file: 'hollow-bell-linux.zip', platform: 'linux', version: '3.1', gb: 0.31 },
    { id: '710702', file: 'HollowBell-Setup.exe', platform: 'windows', version: '3.1', gb: 0.33, setup: true },
  ],
};

/** Amazon Games keeps no cloud saves and has no DLC (nile has neither); Steam's cloud is Steam's. */
function fakeHasCloud(source: FakeSource): boolean {
  return source === 'gog' || source === 'epic';
}

type Seed = Partial<StoreGame> & { id: string; title: string; hue: string; dl: number; disk: number; source?: FakeSource };

const SEEDS: Seed[] = [
  {
    id: '1001', title: 'Ashen Tide', hue: 'hsl(12 55% 38%)', installed: true, installed_platform: 'linux', version: '1.0.4', dl: 14.2, disk: 21.6,
    cloud: 'synced', platforms: ['linux', 'windows'], origin: 'gogdl', developer: 'Lantern Works', year: '2021', genres: ['RPG'],
    dlc: [
      { id: '2001', title: 'Ashen Tide — Original Soundtrack', download_bytes: 0.41 * GB, installed: true },
      { id: '2002', title: 'Ashen Tide — Digital Artbook', download_bytes: 0.12 * GB, installed: false },
    ],
  },
  {
    id: '1002', title: 'Lanternfall', hue: 'hsl(42 60% 36%)', installed: true, installed_platform: 'windows', version: '2.1', update_version: '2.2', dl: 32.8, disk: 41.0,
    cloud: 'conflict', platforms: ['windows'], origin: 'gogdl', developer: 'Brine & Ember', year: '2023', genres: ['Strategy'],
  },
  {
    id: '1003', title: 'Brightwater', hue: 'hsl(190 50% 32%)', installed: true, installed_platform: 'linux', version: '1.3', dl: 3.1, disk: 4.4,
    cloud: 'off', platforms: ['linux', 'windows'], origin: 'offline', developer: 'Small Harbor', year: '2019', genres: ['Puzzle'],
  },
  { id: '1004', title: 'Copper Saints', hue: 'hsl(25 45% 30%)', dl: 18.4, disk: 26.0, platforms: ['linux', 'windows'], developer: 'Iron Bell', year: '2022', genres: ['Action'] },
  { id: '1005', title: 'Hush Valley', hue: 'hsl(140 30% 30%)', dl: 6.2, disk: 8.0, platforms: ['windows'], developer: 'Fernlight', year: '2020', genres: ['Adventure'] },
  {
    id: '1006', title: 'Marrowind Keep', hue: 'hsl(300 25% 30%)', dl: 22.0, disk: 30.5, platforms: ['linux', 'windows'], developer: 'Quill Hall', year: '2018', genres: ['RPG'],
    dlc: [
      { id: '2003', title: 'Marrowind Keep — The Sunken Crypt', download_bytes: 2.4 * GB, installed: false },
      { id: '2004', title: 'Marrowind Keep — Soundtrack', download_bytes: 0.3 * GB, installed: false },
    ],
  },
  { id: '1007', title: 'Paper Lanterns', hue: 'hsl(350 45% 40%)', dl: 1.1, disk: 1.6, platforms: ['linux'], developer: 'Origami House', year: '2017', genres: ['Puzzle'] },
  { id: '1008', title: 'Quarry Nine', hue: 'hsl(210 15% 34%)', dl: 9.7, disk: 13.2, platforms: ['windows'], developer: 'Deepcut', year: '2024', genres: ['Simulation'] },
];

/**
 * The prototype's Epic Games games (`stores.js` e1–e6), keyed by a made-up
 * app name. Every Epic game is a Windows build. Iron Orchard and Northern
 * Static start through another company's launcher (Not supported). Glimmer
 * Deep has a DLC so the install dialog's "DLC you own" shows.
 */
const EPIC_SEEDS: Seed[] = [
  {
    source: 'epic', id: 'Starlight', title: 'Starlight Courier', hue: 'hsl(250 45% 36%)', installed: true, installed_platform: 'windows', version: '1.12', dl: 24.0, disk: 31.2,
    cloud: 'synced', platforms: ['windows'], developer: 'Northstar', year: '2022', genres: ['Racing'],
  },
  {
    source: 'epic', id: 'VectorBloom', title: 'Vector Bloom', hue: 'hsl(160 45% 30%)', installed: true, installed_platform: 'windows', version: '3.0.1', dl: 8.8, disk: 11.0,
    cloud: 'none', platforms: ['windows'], developer: 'Petal Logic', year: '2021', genres: ['Puzzle'],
  },
  {
    source: 'epic', id: 'GlimmerDeep', title: 'Glimmer Deep', hue: 'hsl(195 55% 30%)', dl: 45.0, disk: 60.0, platforms: ['windows'], developer: 'Abyssal', year: '2023', genres: ['Action'],
    dlc: [{ id: 'GlimmerDeepTrench', title: 'Glimmer Deep — The Trench', download_bytes: 3.2 * GB, installed: false }],
  },
  {
    source: 'epic', id: 'IronOrchard', title: 'Iron Orchard', hue: 'hsl(20 30% 28%)', dl: 52.0, disk: 70.0, platforms: ['windows'], not_supported: 'the EA app',
    developer: 'Forge North', year: '2022', genres: ['Shooter'],
  },
  {
    source: 'epic', id: 'NorthernStatic', title: 'Northern Static', hue: 'hsl(205 25% 36%)', dl: 38.0, disk: 50.0, platforms: ['windows'], not_supported: 'Ubisoft Connect',
    developer: 'Polar Line', year: '2021', genres: ['Open world'],
  },
  { source: 'epic', id: 'RustbeltRally', title: 'Rustbelt Rally', hue: 'hsl(35 50% 34%)', dl: 12.5, disk: 16.0, platforms: ['windows'], developer: 'Gravel Works', year: '2020', genres: ['Racing'] },
];

/**
 * The prototype's Amazon Games games (`stores.js` a1–a3), keyed by a made-up
 * product id (`amzn1.adg.product.<uuid>`, with dots, as nile's). Every Amazon
 * game is a Windows build. Versions are opaque version ids, as nile's
 * `installed.json` holds them: the UI never shows them.
 */
export const FAKE_AMAZON_VERSION = '4b1f0e2c-7a3d-4c55-9e10-fake-version-1';
export const FAKE_AMAZON_UPDATE = '9d2a6c31-0f4e-4b7a-8c21-fake-version-2';
const AMAZON_SEEDS: Seed[] = [
  {
    source: 'amazon', id: 'amzn1.adg.product.0f6c1d2e-f0a1-4a1e-9c3b-000000000a01', title: 'Fogline', hue: 'hsl(220 20% 34%)', installed: true, installed_platform: 'windows',
    version: FAKE_AMAZON_VERSION, dl: 5.5, disk: 7.0, platforms: ['windows'], developer: 'Mistral', year: '2020', genres: ['Adventure'],
  },
  {
    source: 'amazon', id: 'amzn1.adg.product.5a7e2b9c-e7a2-4d0f-8a61-000000000a02', title: 'Kettle Drum', hue: 'hsl(5 45% 36%)', dl: 2.2, disk: 3.0, platforms: ['windows'],
    developer: 'Brass Band', year: '2019', genres: ['Rhythm'],
  },
  {
    source: 'amazon', id: 'amzn1.adg.product.c3d84f10-10a3-47b2-b5e9-000000000a03', title: 'Lowsun', hue: 'hsl(45 55% 38%)', dl: 15.0, disk: 19.0, platforms: ['windows'],
    developer: 'Dusk Yard', year: '2021', genres: ['Survival'],
  },
];

/**
 * The prototype's Steam games (`stores.js` s1–s7), keyed by a made-up app id.
 * Moonlit Ferry was installed through GRID's Install in Steam; Deep Field
 * Radio and Old Brick Road were installed in Steam itself (outside GRID).
 * Steam's API gives no download size, so a game not installed has none.
 */
/**
 * The ItchStore prototype's itch.io games (`itch.js` i1–i7): Moss Lantern
 * (Linux build), Tin Moon Diner (Windows build, installed with its setup
 * program) and Kiln & Kettle (update 1.1) installed; Paper Fox Run (three
 * builds), Glasswing (one Windows build), Saltmarsh Radio (a setup program
 * with no silent mode) and Hollow Bell (a Linux build and a setup program)
 * to install.
 */
const ITCH_SEEDS: Seed[] = [
  { source: 'itch', id: '48101', title: 'Moss Lantern', hue: 'hsl(95 35% 32%)', installed: true, installed_platform: 'linux', version: '1.4.2', dl: 0.42, disk: 0.61, platforms: ['linux', 'windows'], developer: 'Fernbrook', year: '2023', genres: ['Adventure'], build_file: 'moss-lantern-linux.zip' },
  { source: 'itch', id: '48102', title: 'Tin Moon Diner', hue: 'hsl(205 45% 34%)', installed: true, installed_platform: 'windows', version: '0.9', dl: 0.95, disk: 1.4, platforms: ['windows'], developer: 'Night Shift', year: '2022', genres: ['Simulation'], build_file: 'TinMoonDiner-Setup-0.9.exe', via_installer: true },
  { source: 'itch', id: '48103', title: 'Kiln & Kettle', hue: 'hsl(18 50% 36%)', installed: true, installed_platform: 'linux', version: '1.0', update_version: '1.1', dl: 0.23, disk: 0.3, platforms: ['linux'], developer: 'Pottery Club', year: '2024', genres: ['Puzzle'], build_file: 'kiln-and-kettle-linux.tar.gz' },
  { source: 'itch', id: '48104', title: 'Paper Fox Run', hue: 'hsl(30 70% 40%)', dl: 0.18, disk: 0.26, platforms: ['linux', 'windows'], developer: 'Origami Pals', year: '2021', genres: ['Platformer'] },
  { source: 'itch', id: '48105', title: 'Glasswing', hue: 'hsl(180 35% 30%)', dl: 1.6, disk: 2.2, platforms: ['windows'], developer: 'Prism Hall', year: '2025', genres: ['Action'] },
  { source: 'itch', id: '48106', title: 'Saltmarsh Radio', hue: 'hsl(48 40% 34%)', dl: 0.7, disk: 1.1, platforms: ['windows'], developer: 'Tidal FM', year: '2020', genres: ['Narrative'] },
  { source: 'itch', id: '48107', title: 'Hollow Bell', hue: 'hsl(265 30% 34%)', dl: 0.31, disk: 0.45, platforms: ['linux', 'windows'], developer: 'Belfry', year: '2022', genres: ['Horror'] },
];

/**
 * itch.io collection games the owned list doesn't have: Pebble Post (free,
 * one Linux build) and Lighthouse Static (paid, not owned: "Buy on itch.io").
 */
const ITCH_COLLECTION_SEEDS: Seed[] = [
  { source: 'itch', id: '48201', title: 'Pebble Post', hue: 'hsl(140 30% 34%)', dl: 0.09, disk: 0.12, platforms: ['linux', 'windows'], developer: 'Small Stones', year: '2024', genres: ['Puzzle'] },
  { source: 'itch', id: '48202', title: 'Lighthouse Static', hue: 'hsl(220 35% 30%)', dl: 0.8, disk: 1.2, platforms: ['windows'], developer: 'Night Keeper', year: '2025', genres: ['Horror'] },
];
/** A collection game: its key, and its price in cents (0 = free). */
type FakeCollectionItem = { key: string; price: number };
/**
 * The fake's itch.io collections (an API-key sign-in only). "Cozy picks"
 * holds an installed owned game, an owned game to install, a free game, a
 * paid game the user doesn't own, and two pages GRID hides (an HTML5 game and
 * a soundtrack); "Someday" holds the paid game and an owned one.
 */
export const FAKE_ITCH_COLLECTIONS: { id: number; title: string; items: FakeCollectionItem[]; hidden: number }[] = [
  {
    id: 5101,
    title: 'Cozy picks',
    items: [
      { key: 'itch:48101', price: 499 },
      { key: 'itch:48201', price: 0 },
      { key: 'itch:48104', price: 0 },
      { key: 'itch:48202', price: 999 },
    ],
    hidden: 2,
  },
  { id: 5102, title: 'Someday', items: [{ key: 'itch:48202', price: 999 }, { key: 'itch:48107', price: 300 }], hidden: 0 },
];

/** A refused itch.io collections command (`{code, message}`, an `ItchCollectionsError`). */
function itchCollectionsRefusal(code: ItchCollectionsCode, message: string): Error & { code: ItchCollectionsCode } {
  return Object.assign(new Error(message), { code });
}

/**
 * Steam's collections in the fake (what the Steam client's cloud-storage file
 * would hold): Favorites, a handmade one (with a hidden game, which GRID
 * leaves out), steam-rom-manager's (empty), the dynamic "Installed" (play
 * state 1: GRID evaluates it from the installed games) and Hidden.
 */
const FAKE_STEAM_COLLECTIONS: { id: string; name: string; kind: 'favorites' | 'handmade' | 'dynamic'; keys: string[]; shortcuts?: number }[] = [
  { id: 'favorite', name: 'Favorites', kind: 'favorites', keys: ['steam:9100004', 'steam:9100001'] },
  { id: 'uc-7f3a9c', name: 'Couch co-op', kind: 'handmade', keys: ['steam:9100002', 'steam:9100005', 'steam:9100007'] },
  // steam-rom-manager's: only non-Steam shortcuts, which GRID doesn't list.
  { id: 'srm-emulators', name: 'Emulators', kind: 'handmade', keys: [], shortcuts: 24 },
  { id: 'uc-dyn-installed', name: 'Installed', kind: 'dynamic', keys: [] },
  { id: 'uc-weekend', name: 'Weekend list', kind: 'handmade', keys: [] },
];
/** The games hidden in each store (Steam's Hidden collection, GOG's hidden flag). */
const FAKE_HIDDEN: Partial<Record<FakeSource, string[]>> = { steam: ['steam:9100007'], gog: ['gog:1008'] };
/** GOG's tags in the fake (the user's own, from `getFilteredProducts`). */
const FAKE_GOG_TAGS: { id: string; name: string; keys: string[] }[] = [
  { id: '5002', name: 'Co-op', keys: ['gog:1001', 'gog:1003'] },
  { id: '5001', name: 'backlog', keys: ['gog:1004', 'gog:1005', 'gog:1007', 'gog:1008'] },
  { id: '5003', name: 'Finished', keys: [] },
];

/** A refused `store_collections` (`{code, message}`, a `StoreCollectionsError`). */
function collectionsRefusal(code: StoreCollectionsCode, message: string): Error & { code: StoreCollectionsCode } {
  return Object.assign(new Error(message), { code });
}

const STEAM_SEEDS: Seed[] = [
  { source: 'steam', id: '9100001', title: 'Moonlit Ferry', hue: 'hsl(235 35% 30%)', installed: true, origin: 'steam', dl: 0, disk: 9.1, platforms: [], developer: 'Tideglass', year: '2024' },
  { source: 'steam', id: '9100002', title: 'Deep Field Radio', hue: 'hsl(170 30% 28%)', installed: true, origin: 'steam_outside', dl: 0, disk: 4.0, platforms: [], developer: 'Static Choir', year: '2022' },
  { source: 'steam', id: '9100003', title: 'Old Brick Road', hue: 'hsl(15 35% 32%)', installed: true, origin: 'steam_outside', dl: 0, disk: 14.0, platforms: [], developer: 'Kiln', year: '2018' },
  { source: 'steam', id: '9100004', title: 'Quiet Comet', hue: 'hsl(265 30% 36%)', dl: 0, disk: 8.0, platforms: [], developer: 'Slow Orbit', year: '2025' },
  { source: 'steam', id: '9100005', title: 'Harbor of Bells', hue: 'hsl(200 40% 38%)', dl: 0, disk: 24.0, platforms: [], developer: 'Chime', year: '2023' },
  { source: 'steam', id: '9100006', title: 'Rime Assembly', hue: 'hsl(185 25% 40%)', dl: 0, disk: 6.0, platforms: [], developer: 'Frostbyte Co.', year: '2021' },
  { source: 'steam', id: '9100007', title: 'Signal Lost', hue: 'hsl(0 0% 26%)', dl: 0, disk: 35.0, platforms: [], developer: 'Dead Air', year: '2020' },
];

/** The store tool's name and the origin its installs get (Steam: "steam", its client's). */
function toolOf(source: FakeSource): 'gogdl' | 'legendary' | 'nile' | 'steam' | 'butler' {
  return source === 'epic' ? 'legendary' : source === 'amazon' ? 'nile' : source === 'steam' ? 'steam' : source === 'itch' ? 'butler' : 'gogdl';
}

/** The store's name as the UI writes it (kept local: the fake imports no UI module). */
function nameOf(source: FakeSource): string {
  return source === 'epic' ? 'Epic Games' : source === 'amazon' ? 'Amazon Games' : source === 'steam' ? 'Steam' : source === 'itch' ? 'itch.io' : 'GOG';
}

/** Where Steam keeps a game (the fake's library folder). */
function steamDir(title: string): string {
  return `~/.local/share/Steam/steamapps/common/${title.replace(/[^A-Za-z0-9]+/g, '')}`;
}

function folderOf(source: FakeSource, title: string): string {
  return `~/Games/GRID/stores/${source}/${title.replace(/[^A-Za-z0-9]+/g, '')}`;
}

/** A cover as an inline SVG: the prototype's coloured tile with the title. */
export function fakeCover(title: string, hue: string): string {
  const esc = title.replace(/&/g, '&amp;').replace(/</g, '&lt;');
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="400"><rect width="300" height="400" fill="${hue}"/><text x="150" y="210" font-family="system-ui,sans-serif" font-size="26" font-weight="600" fill="rgba(255,255,255,.85)" text-anchor="middle">${esc}</text></svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

function game(s: Seed): StoreGame {
  const source = s.source ?? 'gog';
  const cloudy = fakeHasCloud(source);
  return {
    key: `${source}:${s.id}`,
    source,
    store_id: s.id,
    title: s.title,
    installed: s.installed ?? false,
    cover: fakeCover(s.title, s.hue),
    screenshots: [0, 1, 2, 3].map((i) => fakeCover(`${s.title} ${i + 1}`, s.hue)),
    description: `${s.title} is a placeholder title. The real Overview shows the store’s own description here, split into paragraphs.\n\nRelated games aren’t shown for store games: the store doesn’t say which games it relates.`,
    developer: s.developer ?? '',
    genres: s.genres ?? [],
    year: s.year ?? '',
    platforms: s.platforms ?? ['windows'],
    installed_platform: s.installed_platform ?? null,
    download_bytes: Math.round(s.dl * GB),
    disk_bytes: Math.round(s.disk * GB),
    version: s.version ?? '',
    update_version: s.update_version ?? '',
    origin: s.installed ? (s.origin ?? toolOf(source)) : null,
    not_supported: s.not_supported ?? '',
    dlc: (s.dlc ?? []).map((d) => ({ ...d, download_bytes: Math.round(d.download_bytes) })),
    cloud: s.installed && cloudy ? (s.cloud ?? 'synced') : 'unknown',
    last_sync: s.installed && cloudy ? NOW() - 2 * 3600 : 0,
    install_dir: s.installed ? (source === 'steam' ? steamDir(s.title) : folderOf(source, s.title)) : '',
    compat_tool: s.installed_platform === 'windows' ? 'GE-Proton10-17' : '',
    ...(source === 'itch' ? { build_file: s.installed ? (s.build_file ?? '') : '', via_installer: s.installed ? (s.via_installer ?? false) : false } : {}),
  };
}

export function baseStatus(source: FakeSource = 'gog'): StoreStatus {
  if (source === 'epic') return baseEpicStatus();
  if (source === 'amazon') return baseAmazonStatus();
  if (source === 'steam') return baseSteamStatus();
  if (source === 'itch') return baseItchStatus();
  return {
    source: 'gog',
    connection: 'connected',
    username: FAKE_USERNAME,
    tool: {
      name: 'gogdl',
      version: '1.4.0',
      state: 'installed',
      size_bytes: Math.round(0.94 * MB),
      error: '',
      license: 'GPL-3.0',
      source_url: 'https://github.com/Heroic-Games-Launcher/heroic-gogdl',
      done: 0,
      total: 0,
    },
    owned: 'ready',
    owned_error: '',
    owned_count: 8,
    installed_count: 3,
    installed_bytes: 0,
    refreshed_at: NOW() - 300,
    cloud_saves: true,
    install_dir: '~/Games/GRID/stores/gog',
    in_rail: true,
    steam: null,
    last_error: '',
  };
}

/** The Epic Games status: signed in as SamPlays, legendary installed (the pin's data, plan package C). */
export function baseEpicStatus(): StoreStatus {
  return {
    source: 'epic',
    connection: 'connected',
    username: FAKE_EPIC_USERNAME,
    tool: {
      name: 'legendary',
      version: '0.21.1',
      state: 'installed',
      size_bytes: Math.round(3.1 * MB),
      error: '',
      license: 'GPL-3.0',
      source_url: 'https://github.com/legendary-gl/legendary',
      done: 0,
      total: 0,
    },
    owned: 'ready',
    owned_error: '',
    owned_count: 6,
    installed_count: 2,
    installed_bytes: 0,
    refreshed_at: NOW() - 300,
    cloud_saves: true,
    install_dir: '~/Games/GRID/stores/epic',
    in_rail: true,
    steam: null,
    last_error: '',
  };
}

/**
 * The Amazon Games status: signed in as sam.plays, nile installed (the pin's
 * real data, plan package C: 1.2.0, the Linux x86_64 asset's 11 MB; the
 * prototype's "1.1.2 · 9 MB" are placeholders). No cloud saves.
 */
export function baseAmazonStatus(): StoreStatus {
  return {
    source: 'amazon',
    connection: 'connected',
    username: FAKE_AMAZON_USERNAME,
    tool: {
      name: 'nile',
      version: '1.2.0',
      state: 'installed',
      size_bytes: 11113264,
      error: '',
      license: 'GPL-3.0',
      source_url: 'https://github.com/imLinguin/nile',
      done: 0,
      total: 0,
    },
    owned: 'ready',
    owned_error: '',
    owned_count: 3,
    installed_count: 1,
    installed_bytes: 0,
    refreshed_at: NOW() - 3 * 86400,
    cloud_saves: false,
    install_dir: '~/Games/GRID/stores/amazon',
    in_rail: true,
    steam: null,
    last_error: '',
  };
}

/**
 * The itch.io status (prototype `ST.stores.itch`): signed in as sam-plays in
 * the browser, butler installed (the pin: 15.32.0, the linux-amd64 zip's
 * 10734695 bytes, MIT), four entries hidden.
 */
export function baseItchStatus(): StoreStatus {
  return {
    source: 'itch',
    connection: 'connected',
    username: FAKE_ITCH_USERNAME,
    tool: {
      name: 'butler',
      version: '15.32.0',
      state: 'installed',
      size_bytes: 10734695,
      error: '',
      license: 'MIT',
      source_url: 'https://github.com/itchio/butler',
      done: 0,
      total: 0,
    },
    owned: 'ready',
    owned_error: '',
    owned_count: 7,
    installed_count: 3,
    installed_bytes: 0,
    refreshed_at: NOW() - 300,
    cloud_saves: false,
    install_dir: '~/Games/GRID/stores/itch',
    in_rail: true,
    steam: null,
    itch: { signed_in_with: 'browser', hidden: { browser: 2, macos_only: 1, not_game: 1 } },
    last_error: '',
  };
}

/**
 * The Steam status (prototype `ST.stores.steam`): SteamID64 …0001 as SamPlays,
 * the key saved and working, the client at /usr/bin/steam, two local
 * accounts. No tool (an empty `ToolStatus`), no cloud saves, no install
 * folder of GRID's. The key itself is never in a status.
 */
export function baseSteamStatus(): StoreStatus {
  return {
    source: 'steam',
    connection: 'connected',
    username: FAKE_STEAM_PERSONA,
    tool: { name: '', version: '', state: 'not_installed', size_bytes: 0, error: '', license: '', source_url: '', done: 0, total: 0 },
    owned: 'ready',
    owned_error: '',
    owned_count: 7,
    installed_count: 3,
    installed_bytes: 0,
    refreshed_at: NOW() - 300,
    cloud_saves: false,
    install_dir: '',
    in_rail: true,
    steam: {
      client_path: FAKE_STEAM_CLIENT,
      steam_id: FAKE_STEAM_ID,
      key: 'ok',
      key_tail: '',
      accounts: [
        { persona: FAKE_STEAM_PERSONA, steam_id: FAKE_STEAM_ID, most_recent: true },
        { persona: 'couchguest', steam_id: FAKE_STEAM_GUEST_ID, most_recent: false },
      ],
      uninstalling: [],
    },
    last_error: '',
  };
}

/** The tool error on a computer older than nile's glibc floor: grid-core's `NILE_SYSTEM_TOO_OLD`, word for word (plan, spike 1). */
export const FAKE_NILE_GLIBC_ERROR = "nile can't run on this computer: it needs a newer Linux system (glibc 2.35 or later).";

/** The prototype's dashed "Prototype" select, as named scenarios. */
export type FakeScenario =
  | 'normal'
  | 'loading'
  | 'emptyInstalled'
  | 'everythingInstalled'
  | 'toolMissing'
  | 'toolInstalling'
  | 'toolFailed'
  | 'needsPython'
  | 'needsGlibc'
  | 'expired'
  | 'notConnected'
  | 'notConnectedNothing'
  | 'ownedError'
  | 'update'
  | 'cloudConflict'
  // Steam's (prototype `stProtoSelect`'s Steam list).
  | 'nokey'
  | 'private'
  | 'badkey'
  | 'noclient';

export const FAKE_SCENARIOS: readonly FakeScenario[] = [
  'normal', 'loading', 'emptyInstalled', 'everythingInstalled', 'toolMissing', 'toolInstalling', 'toolFailed', 'needsPython', 'needsGlibc', 'expired', 'notConnected', 'notConnectedNothing',
  'ownedError', 'update', 'cloudConflict', 'nokey', 'private', 'badkey', 'noclient',
];

/** The SteamID64 form GRID checks before it asks Steam (17 digits, starting 7656). */
function steamIdForm(id: string): boolean {
  return /^7656[0-9]{13}$/.test(id.trim());
}

/** The offline installers the fake file chooser offers (the prototype's ST_FILES). */
export const FAKE_INSTALLERS: readonly { path: string; insp: () => InstallerInspection }[] = [
  { path: '/home/player/Downloads/paper_lanterns_1_1_0_60321.sh', insp: () => found('linux_sh', '1007', 'Paper Lanterns', '1.1.0', 1.1, { kind: 'install' }) },
  { path: '/home/player/Downloads/setup_quarry_nine_1.4_(64bit)_(69001).exe', insp: () => found('windows_exe', '1008', 'Quarry Nine', '1.4', 9.4, { kind: 'install' }) },
  { path: '/home/player/Downloads/ashen_tide_1_0_5_71240.sh', insp: () => found('linux_sh', '1001', 'Ashen Tide', '1.0.5', 6.3, { kind: 'update', installed_version: '1.0.4' }) },
  { path: '/home/player/Downloads/ashen_tide_digital_artbook_71299.sh', insp: () => found('linux_sh', '2002', 'Ashen Tide — Digital Artbook', '', 0.118, { kind: 'dlc', base_title: 'Ashen Tide' }) },
  { path: '/home/player/Downloads/setup_ashen_tide_1.0.4_(64bit)_(71234).exe', insp: () => refused('windows_exe', 'Ashen Tide is installed here as the Linux version', 'This is the Windows version’s installer. To switch, uninstall Ashen Tide first, then open this installer again.') },
  { path: '/home/player/Downloads/setup_marrowind_keep_1.2_(64bit)_(70555).exe', insp: () => refused('windows_exe', 'Part of this installer is missing', 'This installer comes in 6 parts. setup_marrowind_keep_1.2_(64bit)_(70555)-1.bin isn’t in the same folder. Download every part from your GOG library and put them beside the .exe.') },
  { path: '/home/player/Downloads/setup_tidewater_tales_dlc_(55120).exe', insp: () => refused('windows_exe', 'This is DLC for Tidewater Tales, which isn’t installed', 'Install Tidewater Tales first, from GOG or from its own installer. Then install this DLC.') },
  { path: '/home/player/Downloads/ashen_tide_1.0.4_71234.pkg', insp: () => refused('mac_pkg', 'This is a macOS installer', 'GRID installs GOG’s Linux (.sh) and Windows (.exe) installers. Download one of those from your GOG library.') },
  { path: '/home/player/Downloads/Moonrise_Setup.exe', insp: () => refused('windows_exe', 'This isn’t a GOG installer', 'Moonrise_Setup.exe has no GOG game info in it. GRID reads GOG’s own setup_….exe and ….sh installers.') },
];

function found(kind: InstallerInspection['kind'], id: string, title: string, version: string, gb: number, verdict: InstallerInspection['verdict']): InstallerInspection {
  const seed = SEEDS.find((s) => s.id === id);
  return { path: '', kind, key: `gog:${id}`, title, cover: seed ? fakeCover(seed.title, seed.hue) : '', version, bytes: Math.round(gb * GB), verdict, free_bytes: 412 * GB };
}

function refused(kind: InstallerInspection['kind'], title: string, body: string): InstallerInspection {
  return { path: '', kind, key: null, title: '', cover: '', version: '', bytes: 0, verdict: { kind: 'refused', title, body }, free_bytes: null };
}

export type FakeEmit = (event: string, payload: unknown) => void;

/** Thrown for a command the fake does not answer. */
export const NOT_HANDLED = Symbol('not handled');

let nextEntryId = 9000;

function entry(partial: Partial<DownloadEntry> & { kind: DownloadKind; title: string; source_id: string }): DownloadEntry {
  nextEntryId += 1;
  return {
    id: nextEntryId,
    job: 'store',
    rom_id: 0,
    platform: 'GOG',
    status: 'queued',
    downloaded_bytes: 0,
    total_bytes: 0,
    speed_bps: 0,
    install_processed_bytes: 0,
    install_total_bytes: 0,
    error: '',
    detail: '',
    drive_id: '',
    drive_name: '',
    drive_label: '',
    batch: 0,
    phase: 'none',
    failure: null,
    ...partial,
  };
}

/** The store a command is for: its `source` argument, else its game key's store, else GOG. */
function sourceOf(args: Record<string, unknown>, g: StoreGame | null): FakeSource {
  const src = typeof args.source === 'string' ? args.source : (g?.source ?? (typeof args.key === 'string' ? args.key.split(':')[0] : ''));
  return asFakeSource(src);
}

/**
 * The fake backend. `emit` sends events to the app (the dev mock wires it to
 * Tauri's mocked event bus; tests pass a spy). `tick()` moves running jobs on
 * (the dev mock calls it on a timer; tests call it by hand).
 */
/** The backend's ended Steam rows (`queue::ExternalOutcome::line`). */
export const FAKE_STOPPED_WAITING = 'Not installed · you stopped waiting for Steam';
export const FAKE_TIMED_OUT = 'Not installed · Steam didn’t start the download in 5 minutes';

export class FakeStores {
  statuses: Record<FakeSource, StoreStatus> = { gog: baseStatus('gog'), epic: baseEpicStatus(), amazon: baseAmazonStatus(), steam: baseSteamStatus(), itch: baseItchStatus() };
  games: StoreGame[] = [...SEEDS.map(game), ...EPIC_SEEDS.map(game), ...AMAZON_SEEDS.map(game), ...STEAM_SEEDS.map(game), ...ITCH_SEEDS.map(game)];
  /** itch.io collection games the owned list doesn't have (one joins `games` when it installs). */
  itchCollectionExtras: StoreGame[] = ITCH_COLLECTION_SEEDS.map(game);
  /** The itch.io pages GRID asked to open (Buy on itch.io, Open itch.io). */
  itchOpenedPages: string[] = [];
  /** Makes the next `store_collections` for a store refuse with this code (tests, `__gridFake`). */
  collectionsFailure: Partial<Record<'steam' | 'gog', StoreCollectionsCode>> = {};
  /** Steam: the client has no `userdata/` folder for the account (`not_found`). */
  steamUserdataMissing = false;
  /** The next itch.io browser sign-in's and pasted key's outcomes. */
  nextItchLogin: FakeItchLogin = 'ok';
  nextItchKey: FakeItchKey = 'ok';
  /** How long the fake "browser" takes before it answers (ms); `0` waits for `itchFinish()`. */
  itchBrowserMs = 0;
  /** How long a pasted key's check takes (ms; tests set 0). */
  itchKeyDelayMs = 900;
  /** itch.io's connection before the browser step (it comes back on Cancel or a failure). */
  private itchBefore: StoreStatus['connection'] | null = null;
  /** The build each itch.io install row installs. */
  private itchJobs = new Map<number, FakeUpload>();
  /** Ticks an itch.io setup window stays open. */
  private itchWizard = new Map<number, number>();
  /**
   * A setup program may open its window (the desktop); `false` is TV mode,
   * which installs silently only: a setup program with no silent mode fails
   * and keeps it (TVItchStore README § Downloads).
   */
  wizardAllowed = true;
  /** The next Steam Test's answer, once (the prototype's "next Test result" button); `null` follows the key and SteamID64. */
  nextSteamTest: SteamTestResult | null = null;
  /** How long a Steam Test waits, so "Asking Steam…" shows (ms; tests set 0). */
  steamDelayMs = 700;
  entries: DownloadEntry[] = [];
  driveGames: DriveStoreGame[] = [];
  cloud: Record<string, StoreCloudState> = {};
  settings: Record<string, StoreGameSettings> = {};
  /** The next sign-in's outcome (the prototype's dashed buttons). */
  nextLogin: 'connected' | 'failed' | 'cancelled' = 'connected';
  emit: FakeEmit;
  /** Each store's games before a scenario that changes what is installed, so `normal` restores them. */
  private snapshots: Partial<Record<FakeSource, StoreGame[]>> = {};

  /** GOG's status (the fake's first store; most tests read only this one). */
  get status(): StoreStatus {
    return this.statuses.gog;
  }
  set status(next: StoreStatus) {
    this.statuses.gog = next;
  }

  constructor(emit: FakeEmit = () => {}) {
    this.emit = emit;
    // The prototype starts Amazon Games with its login expired (`ST.proto.amazon`).
    this.statuses.amazon.connection = 'expired';
    this.cloud['gog:1002'] = {
      state: 'conflict',
      synced_at: NOW() - 3 * 86400,
      locations: ['~/Games/GRID/stores/gog/Lanternfall/pfx/drive_c/users/steamuser/Saved Games/Lanternfall'],
      conflict: { local_at: NOW() - 3600, local_files: 3, local_bytes: Math.round(2.1 * MB), cloud_at: NOW() - 3 * 3600, cloud_files: 3, cloud_bytes: Math.round(2.0 * MB) },
    };
  }

  /** The prototype's boot: one GOG install running at 38%, one queued, and a failed Epic Games install. */
  bootJobs(): void {
    const cs = this.games.find((g) => g.store_id === '1004')!;
    const hv = this.games.find((g) => g.store_id === '1005')!;
    this.entries.push(
      entry({ kind: 'store_install', title: cs.title, source_id: cs.key, status: 'downloading', phase: 'downloading', total_bytes: cs.download_bytes, downloaded_bytes: Math.round(cs.download_bytes * 0.38), speed_bps: 41.2 * MB }),
      entry({ kind: 'store_install', title: hv.title, source_id: hv.key, status: 'queued' }),
    );
    // The prototype's failed Epic Games row (`stBoot`).
    const gd = this.games.find((g) => g.key === 'epic:GlimmerDeep')!;
    this.entries.push(
      entry({ kind: 'store_install', title: gd.title, source_id: gd.key, platform: 'Epic Games', status: 'failed', error: 'legendary stopped: Epic’s download server didn’t answer' }),
    );
    // The prototype's Steam install that Steam runs, at 52% (`stBoot`'s jboot3).
    const qc = this.games.find((g) => g.key === 'steam:9100004')!;
    this.entries.push(this.externalRow(qc, 0.52));
    // Steam's install window for Signal Lost was cancelled: it waits until
    // Stop waiting (`stBoot`'s jboot4); Rime Assembly shows the timeout row.
    const sl = this.games.find((g) => g.key === 'steam:9100007')!;
    this.entries.push(this.externalRow(sl, 0, -1));
    const ra = this.games.find((g) => g.key === 'steam:9100006')!;
    this.entries.push({ ...this.externalRow(ra), status: 'cancelled', detail: FAKE_TIMED_OUT });
  }

  /**
   * A Steam install row: no slot, "Managed by Steam" (`queue::admit_store_external`).
   * `wait`: ticks until Steam "writes the manifest" (the row reads "Waiting for
   * Steam to start the download" until then); `-1` waits until Stop waiting.
   */
  externalRow(g: StoreGame, pct = 0, wait = 0): DownloadEntry {
    const total = g.disk_bytes || 6 * GB;
    const e = entry({
      kind: 'store_external',
      title: g.title,
      source_id: g.key,
      platform: 'Steam',
      status: 'downloading',
      phase: wait !== 0 ? 'waiting_for_store' : 'none',
      total_bytes: total,
      downloaded_bytes: Math.round(total * pct),
    });
    if (wait !== 0) this.waits.set(e.id, wait);
    return e;
  }

  /** Ticks left before a waiting Steam row starts (`-1`: never). */
  private waits = new Map<number, number>();

  /** One store's games. */
  gamesOf(source: FakeSource): StoreGame[] {
    return this.games.filter((g) => g.source === source);
  }

  library(source: FakeSource = 'gog'): StoreLibrary {
    const status = this.statuses[source];
    const own = this.gamesOf(source);
    const installed = own.filter((g) => g.installed);
    status.installed_count = installed.length;
    status.installed_bytes = installed.reduce((t, g) => t + g.disk_bytes, 0);
    status.owned_count = own.length;
    const keyOk = source !== 'steam' || status.steam?.key === 'ok';
    const avail = status.owned === 'ready' && status.connection === 'connected' && keyOk ? own.filter((g) => !g.installed) : [];
    const steam = status.steam ? { ...status.steam, accounts: status.steam.accounts.map((a) => ({ ...a })) } : null;
    // Steam: its rows go on Disconnect, and the Library lists none while the client is missing.
    if (source === 'steam' && (status.connection === 'not_connected' || status.steam?.client_path === '')) {
      return { status: { ...status, steam, installed_count: 0, installed_bytes: 0 }, installed: [], available: avail, hidden_keys: [] };
    }
    const listed = new Set([...installed, ...avail].map((g) => g.key));
    const hidden_keys = status.connection === 'not_connected' ? [] : (FAKE_HIDDEN[source] ?? []).filter((k) => listed.has(k));
    return { status: { ...status, steam }, installed, available: avail, hidden_keys };
  }

  /** `store_collections`: Steam's collections or GOG's tags, with the hidden games, matched to the library. */
  storeCollections(source: string): StoreCollections {
    if (source !== 'steam' && source !== 'gog') throw collectionsRefusal('unsupported', 'GRID shows collections for Steam and GOG only.');
    const failure = this.collectionsFailure[source];
    if (failure) {
      const words: Record<StoreCollectionsCode, string> = {
        unreadable: source === 'steam' ? 'GRID couldn’t read your Steam collections. Open Steam so it saves them again, then try again.' : 'GOG didn’t send your tags. Try again later.',
        network: 'GRID couldn’t reach GOG. Check your connection.',
        login_expired: 'Your GOG login expired. Sign in to GOG again.',
        unsupported: 'GRID shows collections for Steam and GOG only.',
      };
      throw collectionsRefusal(failure, words[failure]);
    }
    const empty = (state: StoreCollections['state']): StoreCollections => ({ state, collections: [], hidden_keys: [] });
    const status = this.statuses[source];
    if (status.connection === 'not_connected') return empty('not_connected');
    if (source === 'steam' && (status.steam?.client_path === '' || this.steamUserdataMissing)) return empty('not_found');
    const lib = this.library(source);
    const games = [...lib.installed, ...lib.available];
    const listed = new Set(games.map((g) => g.key));
    const hidden = new Set(lib.hidden_keys);
    const shown = (keys: readonly string[]) => keys.filter((k) => listed.has(k) && !hidden.has(k));
    const notShown = (keys: readonly string[]) => keys.length - shown(keys).length;
    const byName = (a: StoreCollection, b: StoreCollection) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' });
    const out: StoreCollection[] = [];
    if (source === 'steam') {
      const middle: StoreCollection[] = [];
      for (const c of FAKE_STEAM_COLLECTIONS) {
        const keys =
          c.kind === 'dynamic'
            ? lib.installed
                .filter((g) => !hidden.has(g.key))
                .sort((a, b) => a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }))
                .map((g) => g.key)
            : shown(c.keys);
        const unlisted =
          c.kind === 'dynamic' ? lib.installed.filter((g) => hidden.has(g.key)).length : notShown(c.keys) + (c.shortcuts ?? 0);
        const entry: StoreCollection = { id: c.id, name: c.name, kind: c.kind, game_keys: keys, not_shown: unlisted };
        if (c.kind === 'favorites') {
          if (keys.length > 0) out.push(entry);
        } else middle.push(entry);
      }
      out.push(...middle.sort(byName));
    } else {
      out.push(...FAKE_GOG_TAGS.map((t): StoreCollection => ({ id: t.id, name: t.name, kind: 'tag', game_keys: shown(t.keys), not_shown: notShown(t.keys) })).sort(byName));
    }
    if (lib.hidden_keys.length > 0) out.push({ id: 'hidden', name: 'Hidden games', kind: 'hidden', game_keys: [...lib.hidden_keys], not_shown: 0 });
    return { state: 'ok', collections: out, hidden_keys: [...lib.hidden_keys] };
  }

  /** Replaces one store's games, keeping the others. */
  private setGamesOf(source: FakeSource, list: StoreGame[]): void {
    this.games = [...this.games.filter((g) => g.source !== source), ...list];
  }

  /** Applies a prototype state to one store. The base data comes back first, then the state applies. */
  scenario(s: FakeScenario, source: FakeSource = 'gog'): void {
    this.statuses[source] = baseStatus(source);
    const saved = this.snapshots[source];
    if (saved) {
      this.setGamesOf(source, saved);
      delete this.snapshots[source];
    }
    for (const k of Object.keys(this.cloud)) if (k.startsWith('epic:') && source === 'epic') delete this.cloud[k];
    const keep = () => (this.snapshots[source] = this.gamesOf(source).map((g) => ({ ...g })));
    const map = (fn: (g: StoreGame) => StoreGame) => this.setGamesOf(source, this.gamesOf(source).map(fn));
    const tool = toolOf(source);
    const status = this.statuses[source];
    switch (s) {
      case 'loading':
        status.owned = 'loading';
        status.refreshed_at = 0;
        break;
      case 'emptyInstalled':
        keep();
        map((g) => ({ ...g, installed: false, origin: null, installed_platform: null }));
        break;
      case 'everythingInstalled':
        keep();
        map((g) => ({ ...g, installed: true, origin: g.origin ?? tool, installed_platform: g.installed_platform ?? g.platforms[0], version: g.version || '1.0' }));
        break;
      case 'toolMissing':
        status.tool = { ...status.tool, state: 'not_installed', version: '' };
        break;
      case 'toolInstalling':
        status.tool = { ...status.tool, state: 'installing', done: 400_000, total: status.tool.size_bytes };
        break;
      case 'toolFailed':
        status.tool = { ...status.tool, state: 'failed', error: 'the download didn’t match its checksum' };
        break;
      case 'needsPython':
        status.tool = { ...status.tool, state: 'failed', error: 'needs Python 3.10' };
        break;
      case 'needsGlibc':
        status.tool = { ...status.tool, state: 'failed', error: FAKE_NILE_GLIBC_ERROR };
        break;
      case 'expired':
        status.connection = 'expired';
        break;
      case 'notConnected':
        status.connection = 'not_connected';
        status.username = '';
        if (status.itch) status.itch = null;
        if (source === 'itch') this.itchBefore = null;
        status.tool = { ...status.tool, state: 'not_installed' };
        if (status.steam) status.steam = { ...status.steam, steam_id: '', key: 'none' };
        break;
      case 'notConnectedNothing':
        keep();
        status.connection = 'not_connected';
        status.username = '';
        status.in_rail = false;
        map((g) => ({ ...g, installed: false }));
        break;
      case 'ownedError':
        status.owned = 'error';
        status.owned_error = `${nameOf(source)} didn’t answer. Check your connection and try again.`;
        break;
      case 'update': {
        keep();
        const first = this.gamesOf(source).find((g) => g.installed);
        const next = source === 'epic' ? '1.13' : source === 'amazon' ? FAKE_AMAZON_UPDATE : source === 'itch' ? '1.5' : '2.2';
        if (first) map((g) => (g.key === first.key ? { ...g, update_version: next } : g));
        break;
      }
      case 'nokey':
        if (status.steam) status.steam.key = 'none';
        break;
      case 'private':
        if (status.steam) status.steam.key = 'private';
        break;
      case 'badkey':
        if (status.steam) status.steam.key = 'bad';
        break;
      case 'noclient':
        if (status.steam) status.steam.client_path = '';
        break;
      case 'cloudConflict': {
        if (!fakeHasCloud(source)) break;
        keep();
        const first = this.gamesOf(source).find((g) => g.installed && g.cloud !== 'none' && g.cloud !== 'off');
        if (first) {
          map((g) => (g.key === first.key ? { ...g, cloud: 'conflict' } : g));
          // Epic's list-saves gives no file list: the cloud side has no file count.
          this.cloud[first.key] = {
            state: 'conflict',
            synced_at: NOW() - 3 * 86400,
            locations: [`${first.install_dir}/prefix/drive_c/users/steamuser/Saved Games/${first.title}`],
            conflict: {
              local_at: NOW() - 3600,
              local_files: 3,
              local_bytes: Math.round(2.1 * MB),
              cloud_at: NOW() - 3 * 3600,
              cloud_files: source === 'epic' ? null : 3,
              cloud_bytes: Math.round(2.0 * MB),
            },
          };
        }
        break;
      }
      default:
        break;
    }
    status.in_rail = status.connection !== 'not_connected' || (source !== 'steam' && this.gamesOf(source).some((g) => g.installed));
    this.changed();
  }

  /** Emits `stores-changed` and the downloads snapshot. */
  changed(): void {
    this.emit('stores-changed', this.allStatuses());
    this.emitDownloads();
  }

  /** Every store's status, in the rail's order (Amazon Games, Epic Games, GOG). */
  allStatuses(): StoreStatus[] {
    return FAKE_SOURCES.map((src) => this.library(src).status);
  }

  emitDownloads(): void {
    this.emit('downloads-changed', { entries: [...this.entries].reverse() });
  }

  notice(message: string, opts: Partial<StoreNotice> = {}, source: FakeSource = 'gog'): void {
    this.emit('store-notice', { source, message, detail: '', error: false, action: null, ...opts });
  }

  private queue(
    kind: DownloadKind,
    g: StoreGame | null,
    title?: string,
    extra: Partial<DownloadEntry> = {},
    source: FakeSource = asFakeSource(g?.source),
  ): DownloadEntry {
    const busy = this.entries.some((e) => e.kind !== 'store_tool' && e.kind !== 'store_external' && (e.status === 'downloading' || e.status === 'installing'));
    const e = entry({
      kind,
      title: title ?? g?.title ?? '',
      source_id: g?.key ?? source,
      platform: nameOf(source),
      status: busy && kind !== 'store_tool' ? 'queued' : 'downloading',
      total_bytes: g?.download_bytes ?? this.statuses[source].tool.size_bytes,
      phase: kind === 'store_repair' ? 'verifying' : kind === 'store_installer' ? 'unpacking' : kind === 'store_tool' ? 'checksum' : 'downloading',
      ...extra,
    });
    this.entries.push(e);
    this.emitDownloads();
    return e;
  }

  /** Moves running jobs on; finishes those that reach 100%. */
  tick(): void {
    let moved = false;
    for (const e of this.entries) {
      if (e.status !== 'downloading' && e.status !== 'installing') continue;
      moved = true;
      // A Steam row waits until Steam writes the manifest.
      const wait = this.waits.get(e.id);
      if (wait !== undefined) {
        if (wait > 0 && wait - 1 === 0) {
          this.waits.delete(e.id);
          e.phase = 'none';
        } else if (wait > 0) this.waits.set(e.id, wait - 1);
        continue;
      }
      const step = e.kind === 'store_tool' ? 0.22 : e.kind === 'store_repair' ? 0.06 : e.kind === 'store_external' ? 0.003 : 0.02;
      if (e.status === 'downloading') {
        const total = e.total_bytes || GB;
        e.total_bytes = total;
        e.downloaded_bytes = Math.min(total, e.downloaded_bytes + Math.round(total * step));
        e.speed_bps = e.kind === 'store_external' ? 0 : 41.2 * MB;
        if (e.kind === 'store_tool' && e.downloaded_bytes < total) {
          // The card's tool row follows the download (the backend's `ToolStatus.done`).
          const st = this.statuses[asFakeSource(e.source_id)];
          st.tool = { ...st.tool, done: e.downloaded_bytes, total };
          this.emit('stores-changed', this.allStatuses());
        }
        if (e.downloaded_bytes >= total) {
          if (this.itchJobs.get(e.id)?.setup) {
            // An itch.io setup program runs silently after its download.
            e.status = 'installing';
            e.phase = 'installer_silent';
            e.install_total_bytes = total;
            e.install_processed_bytes = 0;
          } else if (e.kind === 'store_install' || e.kind === 'store_update' || e.kind === 'store_dlc') {
            e.status = 'installing';
            e.phase = 'installing';
            e.install_total_bytes = total;
            e.install_processed_bytes = Math.round(total * 0.85);
          } else this.finish(e);
        }
      } else if (e.phase === 'installer_wizard') {
        // The setup window is open until the person finishes it (a few ticks here).
        const left = (this.itchWizard.get(e.id) ?? 0) - 1;
        if (left <= 0) {
          this.itchWizard.delete(e.id);
          this.finish(e);
        } else this.itchWizard.set(e.id, left);
      } else {
        const up = this.itchJobs.get(e.id);
        const step = e.phase === 'installer_silent' ? 0.08 : 0.05;
        e.install_processed_bytes = Math.min(e.install_total_bytes, e.install_processed_bytes + Math.round(e.install_total_bytes * step));
        if (up?.nosilent && e.phase === 'installer_silent' && e.install_processed_bytes >= e.install_total_bytes * 0.3 && !this.wizardAllowed) {
          e.status = 'failed';
          e.failure = { code: 'installer_silent_failed', base_title: '', base_gog_id: '', kept: true, reason: 'its setup program has no silent mode', reason_code: 'no_silent_mode' };
          e.error = "Couldn't run the installer silently: its setup program has no silent mode. The installer was kept.";
          moved = true;
        } else if (up?.nosilent && e.phase === 'installer_silent' && e.install_processed_bytes >= e.install_total_bytes * 0.3) {
          // No silent mode: its setup window opens (Downloads raises the card).
          e.phase = 'installer_wizard';
          this.itchWizard.set(e.id, 10);
        } else if (e.install_processed_bytes >= e.install_total_bytes) this.finish(e);
      }
    }
    if (!this.entries.some((e) => e.kind !== 'store_tool' && e.kind !== 'store_external' && (e.status === 'downloading' || e.status === 'installing'))) {
      const q = this.entries.find((e) => e.status === 'queued');
      if (q) {
        q.status = 'downloading';
        q.phase = q.kind === 'store_repair' ? 'verifying' : q.kind === 'store_installer' ? 'unpacking' : 'downloading';
        moved = true;
      }
    }
    if (moved) this.emitDownloads();
  }

  private finish(e: DownloadEntry): void {
    e.status = 'completed';
    const g = this.games.find((x) => x.key === e.source_id);
    if (e.kind === 'store_tool') {
      const src: FakeSource = asFakeSource(e.source_id);
      const version = baseStatus(src).tool.version;
      this.statuses[src].tool = { ...this.statuses[src].tool, state: 'installed', version };
      e.detail = version;
      this.notice(`${toolOf(src)} installed`, {}, src);
      this.changed();
      return;
    }
    if (!g) return;
    const src: FakeSource = asFakeSource(g.source);
    if (e.kind === 'store_external') {
      g.installed = true;
      g.origin = 'steam';
      g.install_dir = steamDir(g.title);
      e.detail = 'Installed by Steam';
      this.notice(`${g.title} installed`, { action: { kind: 'play', key: g.key } }, src);
      this.changed();
      return;
    }
    if (e.kind === 'store_update') {
      g.version = g.update_version;
      g.update_version = '';
      // Amazon's versions are opaque ids: "Fogline updated" (user decision 2026-11-13).
      this.notice(src === 'amazon' ? `${g.title} updated` : `${g.title} updated to ${g.version}`, {}, src);
    } else if (e.kind === 'store_repair') {
      // nile's verify gives no repaired-file count: the row reads "Verified".
      if (src === 'amazon') this.notice(`${g.title} verified`, {}, src);
      else {
        e.detail = '2 files repaired';
        this.notice(`${g.title}: 2 damaged files were downloaded again`, {}, src);
      }
    } else if (e.kind === 'store_setup') {
      // The steps ran: the row reads "Setup steps done", no card.
    } else if (e.kind === 'store_dlc') {
      for (const d of g.dlc) if (e.title === d.title) d.installed = true;
      this.notice(`${e.title} installed`, {}, src);
    } else {
      g.installed = true;
      g.installed_platform = g.installed_platform ?? (g.platforms.includes('linux') ? 'linux' : 'windows');
      g.version = g.version || (src === 'amazon' ? FAKE_AMAZON_VERSION : '1.0');
      g.origin = e.kind === 'store_installer' ? 'offline' : e.kind === 'store_restore' ? 'drive' : toolOf(src);
      g.cloud = fakeHasCloud(src) ? 'synced' : 'unknown';
      g.last_sync = fakeHasCloud(src) ? NOW() : 0;
      g.install_dir = folderOf(src, g.title);
      g.compat_tool = g.installed_platform === 'windows' ? 'GE-Proton10-17' : '';
      const up = this.itchJobs.get(e.id);
      if (src === 'itch' && up) {
        g.installed_platform = up.platform;
        g.version = up.version;
        g.build_file = up.file;
        g.via_installer = up.setup === true;
        this.itchJobs.delete(e.id);
      }
      this.notice(
        e.kind === 'store_installer' ? `${g.title} installed from its installer` : `${g.title} installed`,
        { action: { kind: 'play', key: g.key } },
        src,
      );
    }
    this.changed();
  }

  /** Answers one `invoke`; `NOT_HANDLED` for a command that isn't a store command. */
  handle(cmd: string, args: Record<string, unknown>): unknown {
    const key = typeof args.key === 'string' ? args.key : '';
    const g = this.games.find((x) => x.key === key) ?? this.itchCollectionExtras.find((x) => x.key === key) ?? null;
    const source: FakeSource = sourceOf(args, g);
    const status = this.statuses[source];
    switch (cmd) {
      case 'stores_status':
        return this.allStatuses();
      case 'store_library':
        return this.library(source);
      case 'store_refresh':
        status.owned = 'loading';
        this.changed();
        setTimeout(() => {
          const own = this.gamesOf(source);
          status.owned = 'ready';
          status.refreshed_at = NOW();
          this.notice(`${nameOf(source)}: ${own.length} games found · ${own.filter((x) => !x.installed).length} to install`, {}, source);
          this.changed();
        }, 1200);
        return null;
      case 'store_check_updates':
        return null;
      case 'store_connect':
        // itch.io has no login window (the backend's `ITCH_SIGNS_IN_IN_BROWSER`).
        if (source === 'itch') throw new Error('itch.io signs in through your web browser, from Settings › Stores.');
        // The login window is the backend's own window; the fake finishes it at once.
        setTimeout(() => {
          const outcome = this.nextLogin;
          const user = source === 'epic' ? FAKE_EPIC_USERNAME : source === 'amazon' ? FAKE_AMAZON_USERNAME : FAKE_USERNAME;
          if (outcome === 'connected') {
            status.connection = 'connected';
            status.username = user;
            status.in_rail = true;
            if (status.tool.state !== 'installed') this.installTool(source);
          }
          this.emit('store-login', {
            source,
            outcome,
            username: outcome === 'connected' ? user : '',
            error: outcome === 'failed' ? `${nameOf(source)} returned an error. Try again.` : '',
          });
          this.changed();
        }, 600);
        return null;
      case 'store_cancel_login':
        if (source === 'itch') this.itchCancel();
        return null;
      case 'itch_open_login_browser':
        return this.itchOpen();
      case 'itch_cancel_login':
        this.itchCancel();
        return null;
      case 'itch_login_api_key':
        return this.itchKey(String(args.key ?? ''));
      case 'store_collections':
        return this.storeCollections(String(args.source ?? ''));
      case 'itch_collections':
        return this.itchCollections();
      case 'itch_collection_games':
        return this.itchCollectionGames(Number(args.collectionId));
      case 'store_open_library':
        // The dev fake opens nothing: it records where it would go.
        this.itchOpenedPages.push(String(args.source ?? '') === 'gog' ? 'https://www.gog.com/account' : 'steam://nav/games');
        return null;
      case 'itch_open_page':
        // The dev fake opens nothing: it records the page.
        this.itchOpenedPages.push(String(args.url ?? ''));
        return null;
      case 'store_disconnect':
        if (source === 'steam' && status.steam) {
          // GRID forgets the SteamID64 and the key; Steam's games leave the Library.
          status.steam = { ...status.steam, steam_id: '', key: 'none' };
          for (const e of this.entries) if (e.kind === 'store_external' && (e.status === 'downloading' || e.status === 'queued')) e.status = 'cancelled';
        }
        status.connection = 'not_connected';
        status.username = '';
        status.tool = { ...status.tool, state: 'not_installed' };
        if (source === 'itch') status.itch = null;
        status.in_rail = source !== 'steam' && this.gamesOf(source).some((x) => x.installed);
        this.changed();
        return null;
      case 'steam_test':
        return this.steamTest(String(args.steamId ?? ''), typeof args.key === 'string' ? args.key : null, false);
      case 'steam_save':
        return this.steamTest(String(args.steamId ?? ''), typeof args.key === 'string' ? args.key : null, true);
      case 'steam_remove_key':
        if (this.statuses.steam.steam) this.statuses.steam.steam.key = 'none';
        this.changed();
        return null;
      case 'steam_recheck_client':
        if (this.statuses.steam.steam) this.statuses.steam.steam.client_path = FAKE_STEAM_CLIENT;
        this.changed();
        return null;
      case 'steam_open':
        this.steamOpen(g, String(args.action ?? ''));
        return null;
      case 'steam_stop_waiting':
        this.stopWaiting(Number(args.entryId));
        return null;
      case 'store_install_tool':
        this.installTool(source);
        return null;
      case 'store_set_install_dir':
        status.install_dir = String(args.path ?? '');
        this.changed();
        return null;
      case 'store_set_cloud_saves':
        status.cloud_saves = Boolean(args.on);
        this.changed();
        return null;
      case 'store_install_options':
        return this.installOptions(g);
      case 'store_install': {
        const req = args.request as StoreInstallRequest;
        let target = this.games.find((x) => x.key === req.key);
        if (!target) {
          // A free itch.io collection game installs without a key; a paid one the user doesn't own can't.
          const extra = this.itchCollectionExtras.find((x) => x.key === req.key);
          if (extra && !this.itchInstallable(extra.key)) throw new Error(`Buy ${extra.title} on itch.io first, then install it here.`);
          if (extra) this.games.push(extra);
          target = extra;
        }
        if (!target) throw new Error('No such game');
        target.installed_platform = req.platform;
        const queued = this.queue('store_install', target);
        if (target.source === 'itch') {
          // The chosen build (its upload), else the default one.
          const ups = FAKE_ITCH_UPLOADS[target.store_id] ?? [];
          const up = ups.find((u) => u.id === req.upload_id) ?? ups.find((u) => u.platform === 'linux') ?? ups[0];
          if (up) {
            this.itchJobs.set(queued.id, up);
            queued.total_bytes = Math.round(up.gb * GB);
            target.installed_platform = up.platform;
          }
        }
        return null;
      }
      case 'store_update':
        if (g) this.queue('store_update', g);
        return null;
      case 'store_repair':
        if (g) this.queue('store_repair', g);
        return null;
      case 'store_setup_steps':
        // Only the setup steps: nothing to download.
        if (g) this.queue('store_setup', g, undefined, { total_bytes: 0, phase: 'installer_silent' });
        return null;
      case 'store_uninstall':
        if (g) {
          g.installed = false;
          g.update_version = '';
          g.origin = null;
          this.changed();
        }
        return null;
      case 'store_install_dlc': {
        const d = g?.dlc.find((x) => x.id === args.dlcId);
        if (g && d) this.queue('store_dlc', g, d.title, { total_bytes: d.download_bytes });
        return null;
      }
      case 'store_remove_dlc': {
        const d = g?.dlc.find((x) => x.id === args.dlcId);
        if (d) d.installed = false;
        this.changed();
        return null;
      }
      case 'store_game_settings':
        return this.settings[key] ?? this.gameSettings(g);
      case 'store_game_executables': {
        // The prototype's two choices (`stSettingsHTML`).
        const dir = g?.install_dir ?? '';
        const name = (g?.title ?? '').replace(/[^A-Za-z]+/g, '');
        return g?.installed_platform === 'windows'
          ? [`${dir}/${name}.exe`, `${dir}/Launcher.exe`]
          : [`${dir}/start.sh`, `${dir}/game/${name.toLowerCase()}`];
      }
      case 'store_set_game_settings': {
        this.settings[key] = args.settings as StoreGameSettings;
        if (g) g.cloud = (args.settings as StoreGameSettings).cloud_saves ? (g.cloud === 'off' ? 'synced' : g.cloud) : 'off';
        this.changed();
        return null;
      }
      case 'store_cloud_state':
        return this.cloudState(g);
      case 'store_cloud_sync': {
        const st = this.cloudState(g);
        if (g) g.last_sync = NOW();
        return { ...st, state: st.state === 'conflict' ? 'conflict' : 'synced', synced_at: NOW() };
      }
      case 'store_cloud_resolve': {
        if (g) {
          g.cloud = 'synced';
          g.last_sync = NOW();
        }
        delete this.cloud[key];
        this.changed();
        return this.cloudState(g);
      }
      case 'offline_inspect': {
        const path = String(args.path ?? '');
        const hit = FAKE_INSTALLERS.find((f) => f.path === path || f.path.endsWith(`/${path}`));
        const insp = hit ? hit.insp() : refused('windows_exe', 'This isn’t a GOG installer', `${path.split('/').pop()} has no GOG game info in it. GRID reads GOG’s own setup_….exe and ….sh installers.`);
        return { ...insp, path };
      }
      case 'store_free_space':
        return 412 * GB;
      case 'offline_install': {
        const path = String(args.path ?? '');
        const hit = FAKE_INSTALLERS.find((f) => f.path === path);
        const insp = hit?.insp();
        const target = insp?.key ? this.games.find((x) => x.key === insp.key) ?? null : null;
        if (insp?.verdict.kind === 'dlc') {
          const base = this.games.find((x) => x.title === (insp.verdict as { base_title: string }).base_title) ?? null;
          this.queue('store_installer', base, insp.title, { phase: 'unpacking' });
        } else {
          const e = this.queue('store_installer', target, undefined, { phase: insp?.kind === 'windows_exe' ? 'installer_silent' : 'unpacking' });
          if (insp?.kind === 'windows_exe') {
            setTimeout(() => {
              e.phase = 'installer_wizard';
              this.notice(`The ${e.title} installer couldn’t run silently, so its setup window opened. Finish it there; GRID adds the game when it closes.`);
              this.emitDownloads();
            }, 2400);
          }
        }
        return null;
      }
      case 'plan_store_backup':
        return this.backupPlan(String(args.key ?? ''), (args.gameKeys as string[]) ?? []);
      case 'start_store_backup': {
        const keys = (args.gameKeys as string[]) ?? [];
        return { batch: 1, games: keys.length, emulators: 0, firmware: 0 };
      }
      case 'drive_store_games':
        return this.driveGames;
      case 'install_store_from_drive': {
        const dg = this.driveGames.find((x) => x.key === args.gameKey);
        const target = this.games.find((x) => x.key === args.gameKey) ?? null;
        if (dg && target) {
          this.queue('store_restore', target, undefined, {
            phase: dg.layout === 'installer' ? 'copying_installer' : 'copying_from_drive',
            drive_label: 'SAMSUNG T7',
            drive_name: 'Couch kit',
          });
        }
        return null;
      }
      case 'remove_store_from_drive': {
        const keys = (args.gameKeys as string[]) ?? [];
        const before = this.driveGames.length;
        this.driveGames = this.driveGames.filter((x) => !keys.includes(x.key));
        return before - this.driveGames.length;
      }
      default:
        return NOT_HANDLED;
    }
  }

  /** `steam_test` / `steam_save`: the SteamID64's form, then the key (the fixture marker only), then Steam's answer. */
  private async steamTest(steamId: string, key: string | null, save: boolean): Promise<SteamTestResult> {
    const status = this.statuses.steam;
    const card = status.steam!;
    if (!steamIdForm(steamId)) return { kind: 'bad_steam_id' };
    if (key === null && card.key === 'none') throw new Error('Paste your key first.');
    if (this.steamDelayMs > 0) await new Promise((r) => setTimeout(r, this.steamDelayMs));
    let result: SteamTestResult;
    if (this.nextSteamTest !== null) {
      result = this.nextSteamTest;
      this.nextSteamTest = null;
    } else if (key !== null && key !== FAKE_STEAM_KEY) result = { kind: 'bad_key', status: 401 };
    else if (steamId === FAKE_STEAM_GUEST_ID) result = { kind: 'private' };
    else result = { kind: 'ok', owned_count: this.gamesOf('steam').length };
    if (save && (result.kind === 'ok' || result.kind === 'private')) {
      const persona = card.accounts.find((a) => a.steam_id === steamId)?.persona ?? FAKE_STEAM_PERSONA;
      status.connection = 'connected';
      status.username = persona;
      status.in_rail = true;
      status.steam = { ...card, steam_id: steamId, key: result.kind === 'ok' ? 'ok' : 'private' };
      this.notice(
        result.kind === 'ok'
          ? `Steam connected · ${result.owned_count} games owned`
          : 'Steam connected, but your game details are private, so Available is empty',
        { error: result.kind !== 'ok' },
        'steam',
      );
      this.changed();
    }
    return result;
  }

  /** `steam_stop_waiting`: only a Steam row that still waits (`steam.rs` `stop_waiting`). */
  private stopWaiting(id: number): void {
    const e = this.entries.find((x) => x.id === id);
    if (!e || e.kind !== 'store_external' || e.status !== 'downloading') throw new Error('That download isn’t waiting for Steam.');
    if (e.phase !== 'waiting_for_store') throw new Error('Steam has started the download. Pause or cancel it in Steam.');
    this.waits.delete(id);
    e.status = 'cancelled';
    e.phase = 'none';
    e.detail = FAKE_STOPPED_WAITING;
    this.emitDownloads();
  }

  /**
   * `steam_open`: install admits a Steam row the client "runs"; uninstall
   * opens the game's Library page and watches (the store id in
   * `steam.uninstalling`), and "Steam" removes the game 8 s later (the
   * prototype's demo); opening it again while watched starts no second
   * watch; validate only opens Steam.
   */
  private steamOpen(g: StoreGame | null, action: string): void {
    if (!g || g.source !== 'steam') throw new Error('That isn’t a Steam game.');
    if (this.statuses.steam.steam?.client_path === '') throw new Error(FAKE_STEAM_NOT_INSTALLED);
    if (action === 'install') {
      if (this.entries.some((e) => e.source_id === g.key && e.kind === 'store_external' && e.status === 'downloading')) return;
      // Steam starts the download after about 10 s (the prototype's wait).
      this.entries.push(this.externalRow(g, 0, 10));
      this.emitDownloads();
    } else if (action === 'uninstall') {
      const card = this.statuses.steam.steam!;
      if (card.uninstalling.includes(g.store_id)) return;
      card.uninstalling = [...card.uninstalling, g.store_id];
      this.changed();
      setTimeout(() => {
        card.uninstalling = card.uninstalling.filter((id) => id !== g.store_id);
        g.installed = false;
        g.origin = null;
        this.notice(`${g.title} uninstalled`, {}, 'steam');
        this.changed();
      }, 8000);
    }
  }

  /** `itch_open_login_browser`: port 41275 busy refuses at once; else the card waits for the "browser". */
  private itchOpen(): null {
    const status = this.statuses.itch;
    if (this.nextItchLogin === 'port') {
      const why = 'itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key.';
      status.last_error = `Couldn’t sign in to itch.io: ${why}`;
      this.changed();
      throw itchRefusal('port_busy', why);
    }
    if (status.connection === 'waiting_for_browser') return null;
    this.itchBefore = status.connection;
    status.connection = 'waiting_for_browser';
    status.last_error = '';
    // butler installs meanwhile (designer decision 3).
    if (status.tool.state !== 'installed') this.installTool('itch');
    this.changed();
    if (this.itchBrowserMs > 0) setTimeout(() => this.itchFinish(), this.itchBrowserMs);
    return null;
  }

  /** The "browser" answers with `nextItchLogin` (the prototype's "finish in the browser"). */
  itchFinish(): void {
    const status = this.statuses.itch;
    if (status.connection !== 'waiting_for_browser') return;
    const r = this.nextItchLogin;
    const before = this.itchBefore ?? 'not_connected';
    this.itchBefore = null;
    if (r === 'ok' || r === 'port') {
      this.itchConnected('browser');
      return;
    }
    status.connection = before;
    if (r === 'toolfail') {
      for (const e of this.entries) {
        if (e.kind === 'store_tool' && e.source_id === 'itch' && (e.status === 'downloading' || e.status === 'installing')) {
          e.status = 'failed';
          e.error = 'the download didn’t match its checksum, so GRID deleted it';
        }
      }
      status.tool = { ...status.tool, state: 'failed', error: 'the download didn’t match its checksum' };
    }
    const error =
      r === 'denied'
        ? 'You cancelled the itch.io sign-in.'
        : r === 'timeout'
          ? 'The itch.io sign-in took too long. Try again.'
          : r === 'net'
            ? 'couldn’t reach itch.io'
            : 'the download didn’t match its checksum';
    const code = r === 'denied' ? 'denied' : r === 'timeout' ? 'timed_out' : r === 'net' ? 'network' : 'butler_failed';
    status.last_error = `Couldn’t sign in to itch.io: ${error}`;
    this.emit('store-login', { source: 'itch', outcome: 'failed', username: '', error, code, via: 'browser' });
    this.changed();
  }

  /** Connected, by the browser or a key: butler is in, the owned list loads ("itch.io: 7 games found · 4 to install"). */
  private itchConnected(via: 'browser' | 'api_key'): void {
    const status = this.statuses.itch;
    for (const e of this.entries) {
      if (e.kind === 'store_tool' && e.source_id === 'itch' && (e.status === 'downloading' || e.status === 'installing')) this.finish(e);
    }
    const base = baseItchStatus();
    status.connection = 'connected';
    status.username = FAKE_ITCH_USERNAME;
    status.in_rail = true;
    status.tool = { ...base.tool };
    status.itch = { signed_in_with: via, hidden: { ...base.itch!.hidden } };
    status.last_error = '';
    this.emit('store-login', { source: 'itch', outcome: 'connected', username: FAKE_ITCH_USERNAME, error: '', code: '', via });
    this.changed();
    this.handle('store_refresh', { source: 'itch' });
  }

  /** `itch_cancel_login`: the card goes back to how it was (`store-login` `cancelled`). */
  private itchCancel(): void {
    const status = this.statuses.itch;
    if (status.connection !== 'waiting_for_browser') return;
    status.connection = this.itchBefore ?? 'not_connected';
    this.itchBefore = null;
    this.emit('store-login', { source: 'itch', outcome: 'cancelled', username: '', error: '', code: 'cancelled', via: 'browser' });
    this.changed();
  }

  /** Why itch.io's collections can't show (`null` when they can): signed out, or signed in through the browser. */
  private itchCollectionsGate(): 'not_connected' | 'needs_api_key' | null {
    const status = this.statuses.itch;
    if (status.connection !== 'connected') return 'not_connected';
    return status.itch?.signed_in_with === 'api_key' ? null : 'needs_api_key';
  }

  /** Whether a collection game installs: owned (an itch.io game the fake lists, or installed) or free. */
  private itchInstallable(key: string): boolean {
    if (this.games.some((x) => x.key === key)) return true;
    return FAKE_ITCH_COLLECTIONS.some((c) => c.items.some((i) => i.key === key && i.price === 0));
  }

  /** `itch_collections`: the collections after an API-key sign-in, else why not. */
  private itchCollections(): ItchCollections {
    const gate = this.itchCollectionsGate();
    if (gate) return { state: gate, collections: [] };
    return {
      state: 'ok',
      collections: FAKE_ITCH_COLLECTIONS.map((c) => ({ id: c.id, title: c.title, games_count: c.items.length + c.hidden })),
    };
  }

  /** `itch_collection_games`: one collection's games, flagged owned / free / installable. */
  private itchCollectionGames(id: number): ItchCollectionGames {
    const gate = this.itchCollectionsGate();
    if (gate === 'not_connected') throw itchCollectionsRefusal('not_connected', 'Sign in to itch.io first.');
    if (gate === 'needs_api_key') throw itchCollectionsRefusal('needs_api_key', 'itch.io shows your collections to GRID only when you sign in with an API key.');
    const c = FAKE_ITCH_COLLECTIONS.find((x) => x.id === id);
    if (!c) throw itchCollectionsRefusal('other', 'itch.io couldn’t load this collection. Try again later.');
    const games = c.items.flatMap((item) => {
      const owned = this.games.find((x) => x.key === item.key);
      const g = owned ?? this.itchCollectionExtras.find((x) => x.key === item.key);
      if (!g) return [];
      const free = item.price === 0;
      return [{ game: { ...g }, owned: Boolean(owned), free, installable: Boolean(owned) || free, store_url: `https://fake-dev.itch.io/${g.store_id}` }];
    });
    return { collection_id: c.id, games, hidden: c.hidden };
  }

  /** `itch_login_api_key`: butler installs first when missing, then itch.io answers with `nextItchKey`. */
  private async itchKey(key: string): Promise<null> {
    if (key.trim() === '') throw itchRefusal('key_rejected', 'Paste your itch.io API key.');
    const status = this.statuses.itch;
    this.itchCancel();
    if (status.tool.state !== 'installed' && status.tool.state !== 'installing') this.installTool('itch');
    if (this.itchKeyDelayMs > 0) await new Promise((r) => setTimeout(r, this.itchKeyDelayMs));
    if (this.nextItchKey === 'ok') {
      this.itchConnected('api_key');
      return null;
    }
    const error = this.nextItchKey === 'net' ? 'couldn’t reach itch.io' : 'invalid key';
    const code = this.nextItchKey === 'net' ? 'key_network' : 'key_rejected';
    status.last_error = `Couldn’t sign in to itch.io: ${error}`;
    this.emit('store-login', { source: 'itch', outcome: 'failed', username: '', error, code, via: 'api_key' });
    this.changed();
    throw itchRefusal(code, error);
  }

  private installTool(source: FakeSource = 'gog'): void {
    const status = this.statuses[source];
    status.tool = { ...status.tool, state: 'installing', done: 0, total: status.tool.size_bytes };
    this.queue('store_tool', null, toolOf(source), { source_id: source }, source);
    this.notice(`Installing ${toolOf(source)} (${Math.max(1, Math.round(status.tool.size_bytes / MB))} MB) for ${nameOf(source)}…`, {}, source);
    this.changed();
  }

  installOptions(g: StoreGame | null): StoreInstallOptions {
    if (g?.source === 'itch') {
      // The builds GRID can run here, the default (the first Linux build, else the first) first (`upload_options`).
      const ups = FAKE_ITCH_UPLOADS[g.store_id] ?? [];
      const def = Math.max(0, ups.findIndex((u) => u.platform === 'linux'));
      const ordered = ups.length > 0 ? [ups[def], ...ups.filter((_, i) => i !== def)] : [];
      return {
        versions: ordered.map((u, i) => ({
          platform: u.platform,
          recommended: i === 0,
          download_bytes: Math.round(u.gb * GB),
          disk_bytes: Math.round(u.gb * 1.45 * GB),
          upload_id: u.id,
          label: u.label ?? u.file,
          file_name: u.file,
          version: u.version,
          setup: u.setup === true,
          ...(u.platform === 'windows' ? { note: 'Windows build · runs with Proton' } : {}),
        })),
        languages: [],
        default_language: '',
        dlc: [],
        install_dir: folderOf('itch', g.title),
        free_bytes: 412 * GB,
        volume: '/home',
        compat_tool: 'GE-Proton10-17',
      };
    }
    if (g?.source === 'epic' || g?.source === 'amazon') {
      // legendary and nile install the Windows build only, in one language:
      // no Version, no Language; nile has no DLC.
      return {
        versions: [{ platform: 'windows', recommended: true, download_bytes: g.download_bytes, disk_bytes: g.disk_bytes }],
        languages: [],
        default_language: '',
        dlc: g.dlc.map((d) => ({ ...d })),
        install_dir: folderOf(g.source, g.title),
        free_bytes: 412 * GB,
        volume: '/home',
        compat_tool: 'GE-Proton10-17',
      };
    }
    const linux = g?.platforms.includes('linux') ?? false;
    const versions: StoreInstallOptions['versions'] = (g?.platforms ?? ['windows']).map((p) => ({
      platform: p,
      recommended: p === 'linux' || !linux,
      download_bytes: g?.download_bytes ?? 0,
      disk_bytes: g?.disk_bytes ?? 0,
    }));
    return {
      versions,
      languages: g?.store_id === '1006' ? ['English', 'Deutsch', 'Français', 'Polski'] : ['English'],
      default_language: 'English',
      dlc: (g?.dlc ?? []).map((d) => ({ ...d })),
      install_dir: `~/Games/GRID/stores/gog/${(g?.title ?? '').replace(/[^A-Za-z0-9]+/g, '')}`,
      free_bytes: 412 * GB,
      volume: '/home',
      compat_tool: 'GE-Proton10-17',
    };
  }

  private gameSettings(g: StoreGame | null): StoreGameSettings {
    const win = g?.installed_platform === 'windows';
    const name = (g?.title ?? '').replace(/[^A-Za-z]+/g, '');
    return {
      install_dir: g?.install_dir ?? '',
      executable: win ? `${g?.install_dir ?? ''}/${name}.exe` : `${g?.install_dir ?? ''}/start.sh`,
      exe_user_pinned: false,
      launch_parameters: '',
      compat_tool: win ? 'GE-Proton10-17' : '',
      wineprefix: win ? `${g?.install_dir}/${g?.source === 'epic' || g?.source === 'amazon' ? 'prefix' : 'pfx'}` : '',
      cloud_saves: g?.source === 'amazon' ? false : g?.cloud !== 'off',
    };
  }

  private cloudState(g: StoreGame | null): StoreCloudState {
    if (g && this.cloud[g.key]) return this.cloud[g.key];
    // Amazon Games has no cloud saves (the backend answers `off`).
    if (g?.source === 'amazon') return { state: 'off', synced_at: 0, locations: [], conflict: null };
    if (g?.source === 'epic') {
      const state = g.cloud === 'off' ? 'off' : g.cloud === 'none' ? 'none' : 'synced';
      return { state, synced_at: g.last_sync, locations: state === 'none' ? [] : [`${g.install_dir}/prefix/drive_c/users/steamuser/Saved Games/${g.title}`], conflict: null };
    }
    const loc = g?.installed_platform === 'linux' ? `~/.local/share/${(g?.title ?? '').replace(/[^A-Za-z]+/g, '')}/saves` : `${g?.install_dir}/pfx/drive_c/users/steamuser/Saved Games/${g?.title}`;
    const state = g?.cloud === 'off' ? 'off' : g?.cloud === 'none' ? 'none' : 'synced';
    return { state, synced_at: g?.last_sync ?? 0, locations: [loc], conflict: null };
  }

  private backupPlan(drive: string, keys: string[]): StoreBackupPlan {
    const rows = keys.flatMap((k) => {
      const g = this.games.find((x) => x.key === k);
      if (!g) return [];
      const busy = this.entries.some((e) => e.source_id === k && ['queued', 'downloading', 'installing'].includes(e.status));
      const already = this.driveGames.some((x) => x.key === k);
      const installer = g.origin === 'offline';
      return [
        {
          key: k,
          name: g.title,
          layout: (installer ? 'installer' : 'installed') as 'installer' | 'installed',
          detail: installer
            ? `brightwater_1_3_58810.sh · 2.9 GB, and its saves`
            : `Installed with gogdl, which keeps no installer, so the installed files are copied · ${(g.disk_bytes / GB).toFixed(1)} GB, and its saves`,
          bytes: installer ? Math.round(2.9 * GB) : g.disk_bytes,
          windows_prefix_note: g.installed_platform === 'windows',
          already,
          refused: busy ? `${g.title} is being installed or updated. Wait for it to finish.` : '',
        },
      ];
    });
    const bytes = rows.filter((r) => !r.already && !r.refused).reduce((t, r) => t + r.bytes, 0);
    const free = 230 * GB;
    return { drive, rows, bytes_to_write: bytes, free_bytes: free, fits: bytes <= free };
  }

  /** A failed RomM installer-archive row for the Downloads states (fake). */
  failedInstallerRow(title: string, platform: string, failure: JobFailure, error: string): DownloadEntry {
    return entry({ job: 'game', kind: 'base', title, source_id: '', platform, status: 'failed', failure, error });
  }

  /** A running RomM installer-archive row (fake). */
  rommInstallerRow(title: string, platform: string, phase: JobPhase, pct: number): DownloadEntry {
    return entry({
      job: 'game',
      kind: 'base',
      title,
      source_id: '',
      platform,
      status: phase === 'downloading' ? 'downloading' : 'installing',
      phase,
      total_bytes: GB,
      downloaded_bytes: phase === 'downloading' ? Math.round(GB * pct) : GB,
      install_total_bytes: GB,
      install_processed_bytes: Math.round(GB * pct),
      speed_bps: 38.2 * MB,
    });
  }
}
