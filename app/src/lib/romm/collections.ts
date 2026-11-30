// RomM › Platforms and Collections (RommStorefront README § RomM › Platforms
// and Collections, decisions 13–24; TVRommStorefront README § Library › RomM
// › Platforms and Collections; prototype `romm_col.js` / `tvromm_col.js`).
// Pure: the rail keys and folds, the collections' load state the UI reads
// (`stores/rommCollections.svelte.ts` keeps it), the Platforms and
// Collections overviews' tiles and counts, a collection's header, chips and
// panels, and every word both modes show. The desktop and TV mode render these.
import type { GameSummary, Platform, RommCollection, RommCollectionKind } from '../api';
import { NO_EMULATOR_MARKER, savedDefaultFor } from '../emulators/defaults';
import { isHiddenLibraryPlatform } from '../library';
import { showsChips } from '../server/header';
import { platformLabel } from '../server/platformLabel';
import { agoText, plural } from '../gamestores/text';
import type { RommGridItem } from './platformGames';

// ── Keys and folds ───────────────────────────────────────────────────────

/** The Platforms overview's rail key (Library › RomM › Platforms). */
export const ROMM_PLATFORMS_KEY = 'romm:platforms';
/** The Collections overview's rail key (Library › RomM › Collections). */
export const ROMM_COLS_KEY = 'romm:collections';
/** One collection's rail key: ids are unique per kind only. */
export type RommColKey = `romm:collection:${RommCollectionKind}:${number}`;

/** The Platforms row's fold in the shared `[ui] rail_closed` list (desktop and TV). Not listed: open. */
export const ROMM_PLATFORMS_FOLD = 'romm:platforms';
/** The Collections row's fold in the shared `[ui] rail_closed` list. */
export const ROMM_COLS_FOLD = 'romm:collections';

/** A collection's id in the state (`handmade:3`): kind + id. */
export function rommColId(c: Pick<RommCollection, 'kind' | 'id'>): string {
  return `${c.kind}:${c.id}`;
}

export function rommColKey(c: Pick<RommCollection, 'kind' | 'id'>): RommColKey {
  return `romm:collection:${c.kind}:${c.id}`;
}

/** What a rail key names: the Collections overview, one collection, or neither. */
export type RommColView = { kind: 'all' } | { kind: 'one'; id: string };
export function parseRommColKey(key: string | null | undefined): RommColView | null {
  if (!key) return null;
  if (key === ROMM_COLS_KEY) return { kind: 'all' };
  const m = /^romm:collection:(handmade|smart):(\d+)$/.exec(key);
  return m ? { kind: 'one', id: `${m[1]}:${m[2]}` } : null;
}

/** A collection's rail key, either kind. */
export function isRommColKey(key: string): key is RommColKey {
  return parseRommColKey(key)?.kind === 'one';
}

// ── The load state ───────────────────────────────────────────────────────

export type RommColsPhase = 'idle' | 'loading' | 'ok' | 'error';
export type RommColGames = { phase: 'loading' | 'ok' | 'error'; games: GameSummary[] | null };
export type RommColsState = {
  phase: RommColsPhase;
  /** Yours: Favourites first, then by name (the backend's order). */
  own: RommCollection[];
  /** Other people's public ones, by name (the backend's order). */
  public: RommCollection[];
  /** Each opened collection's games, by `rommColId`. */
  games: Record<string, RommColGames>;
  /** When the list last loaded (unix seconds; `0` never). */
  refreshedAt: number;
};

export function emptyRommCols(): RommColsState {
  return { phase: 'idle', own: [], public: [], games: {}, refreshedAt: 0 };
}

/** Public ones by name, then owner (decision 16). The backend sorts by name; this settles ties. */
export function sortPublic(list: readonly RommCollection[]): RommCollection[] {
  const cmp = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: 'base' });
  return [...list].sort((a, b) => cmp(a.name, b.name) || cmp(a.owner, b.owner));
}

/** Every known collection: yours, then public. */
export function allCollections(state: RommColsState): RommCollection[] {
  return [...state.own, ...state.public];
}

/** The collection a key names, or `null`. */
export function findCollection(state: RommColsState, id: string): RommCollection | null {
  return allCollections(state).find((c) => rommColId(c) === id) ?? null;
}

/** The list is there (or reloading with the last answer kept). */
export function colsListed(state: RommColsState): boolean {
  return state.phase === 'ok' || (state.phase === 'loading' && allCollections(state).length > 0);
}

/** Someone else's: "by admin" on the tile, the count line and the rail tooltip (decision 18). */
export function isOthers(state: RommColsState, c: RommCollection): boolean {
  return state.public.some((p) => rommColId(p) === rommColId(c));
}

// ── Games ────────────────────────────────────────────────────────────────

/** A server game on RomM's Emulators platform: never shown in a collection (decision 22). */
export function isEmulatorFile(game: GameSummary, platforms: readonly Platform[]): boolean {
  const p = platforms.find((x) => x.id === game.platform_id);
  if (p) return isHiddenLibraryPlatform(platformLabel(p)) || isHiddenLibraryPlatform(p.slug);
  return isHiddenLibraryPlatform(game.platform_display_name);
}

/** A collection's games split: the ones its grid shows, and the emulator files it doesn't. */
export function colGamesShown(games: readonly GameSummary[], platforms: readonly Platform[]): { shown: GameSummary[]; hidden: number } {
  const shown = games.filter((g) => !isEmulatorFile(g, platforms));
  return { shown, hidden: games.length - shown.length };
}

/** A collection's count: the games its grid shows once loaded, else RomM's count. */
export function colCount(state: RommColsState, c: RommCollection, platforms: readonly Platform[]): number {
  const g = state.games[rommColId(c)]?.games;
  return g ? colGamesShown(g, platforms).shown.length : c.rom_count;
}

// ── Systems without a default emulator ──────────────────────────────────

/** A platform that needs an emulator (not native, not the Emulators shelf) and has no default one. */
export function lacksEmulator(label: string, slug: string, defaults: Record<string, string>): boolean {
  if (!showsChips(label, slug)) return false;
  const name = savedDefaultFor(defaults, label).trim();
  return name === '' || name === NO_EMULATOR_MARKER;
}

/** The systems in a collection with no default emulator, in order of first game: `{label}` for each. */
export function colNoEmulator(games: readonly GameSummary[], platforms: readonly Platform[], defaults: Record<string, string>): string[] {
  const out: string[] = [];
  for (const g of games) {
    const p = platforms.find((x) => x.id === g.platform_id);
    const label = p ? platformLabel(p) : g.platform_display_name;
    if (label === '' || out.includes(label)) continue;
    if (lacksEmulator(label, p?.slug ?? '', defaults)) out.push(label);
  }
  return out;
}

/** "No default emulator: Atari Jaguar", "…: Atari Jaguar, Sega Saturn", "…: 3 systems". */
export function noEmulatorChip(systems: readonly string[]): string {
  return `No default emulator: ${systems.length <= 2 ? systems.join(', ') : `${systems.length} systems`}`;
}

export const NO_EMULATOR_CHIP_TITLE = 'These games install, and play once their system has an emulator. Opens Settings › Systems.';
export const NO_EMULATOR_LINE = 'No default emulator';

// ── The rail ─────────────────────────────────────────────────────────────

export function platformsChevronLabel(open: boolean): string {
  return open ? 'Hide platforms' : 'Show platforms';
}
export function colsChevronLabel(open: boolean): string {
  return open ? 'Hide collections' : 'Show collections';
}
/** A folded row holding the open view: its tooltip (decision 15). */
export function platformsHoldsTitle(label: string): string {
  return `Showing Platforms › ${label}`;
}
export function colsHoldsTitle(name: string): string {
  return `Showing Collections › ${name}`;
}
/** A public collection's rail tooltip: "Family night · by admin". */
export function colRailTitle(c: RommCollection): string {
  return `${c.name} · by ${c.owner}`;
}
export const SMART_MARK_TITLE = 'Smart collection: RomM fills it from its rules';
export const PUBLIC_CAPTION = 'Public';
export const PUBLIC_CAPTION_LABEL = 'Public collections';

// ── The Platforms overview ───────────────────────────────────────────────

export const PLATFORMS_TITLE = { title: 'RomM', sub: 'Platforms' };
export const SYSTEMS_BUTTON = 'Settings › Systems';

/** "10 platforms · 47 games on RomM". */
export function platformsCount(platforms: number, games: number): string {
  return `${plural(platforms, 'platform')} · ${plural(games, 'game')} on RomM`;
}

/** A platform tile's line: "4 games on RomM · 1 installed". */
export function platformTileLine(onRomm: number, installedCount: number): string {
  return `${plural(onRomm, 'game')} on RomM · ${installedCount} installed`;
}

export function platformsNoMatch(query: string): string {
  return `No platforms match “${query.trim()}”`;
}

/** The name matches the overview search. */
export function nameMatches(name: string, query: string): boolean {
  const q = query.trim().toLowerCase();
  return q === '' || name.toLowerCase().includes(q);
}

// ── The Collections overview ─────────────────────────────────────────────

export const COLS_TITLE = { title: 'RomM', sub: 'Collections' };
export const COLS_LOADING = 'Loading your RomM collections…';
export const NONE_OF_YOUR_OWN = 'None of your own yet. Collections you make in RomM’s web app show here, first.';

/** What the overview shows: the tiles, or a state in their place. */
export type RommOverview = 'ok' | 'loading' | 'none' | 'fail';

export function colsOverview(state: RommColsState): RommOverview {
  if (state.phase === 'error') return 'fail';
  if (state.phase !== 'ok') return 'loading';
  return allCollections(state).length === 0 ? 'none' : 'ok';
}

/** "6 yours · 3 public · updated 2 min ago", "3 public · updated …", "No collections · updated …", "Your collections · loading", "Your collections on <host>". */
export function colsOverviewCount(state: RommColsState, now: number, host: string): string {
  const v = colsOverview(state);
  if (v === 'loading') return 'Your collections · loading';
  if (v === 'fail') return `Your collections on ${host}`;
  const ago = `updated ${agoText(state.refreshedAt, now)}`;
  if (v === 'none') return `No collections · ${ago}`;
  return `${state.own.length ? `${state.own.length} yours · ` : ''}${state.public.length} public · ${ago}`;
}

/** Refresh shows while the list is listed (tiles, or none). */
export function colsOverviewRefresh(state: RommColsState): boolean {
  const v = colsOverview(state);
  return v === 'ok' || v === 'none';
}

/** The Public group's note: "Shared by other people on romm.home.lan." (TV: lower case, no stop). */
export function publicNote(host: string, mode: RommMode): string {
  return mode === 'tv' ? `shared by other people on ${host}` : `Shared by other people on ${host}.`;
}

export type RommColTile = {
  key: RommColKey;
  id: string;
  name: string;
  /** The collection's own cover alone (`one`), else up to four game covers; empty: the RomM mark. */
  covers: string[];
  /** The backend sends the owner's cover alone when one is set: a single cover fills the strip. */
  one: boolean;
  star: boolean;
  smart: boolean;
  /** After "Smart ·": "5 games · by admin", "No games · Public". */
  line: string;
  /** The smart rule, or the description; `''` for none. */
  sub: string;
  testId: string;
};

/** "5 games · by admin", "2 games · Public", "No games". */
export function colTileLine(count: number, others: boolean, c: RommCollection): string {
  return `${count ? plural(count, 'game') : 'No games'}${others ? ` · by ${c.owner}` : c.is_public ? ' · Public' : ''}`;
}

export function colTile(state: RommColsState, c: RommCollection, platforms: readonly Platform[]): RommColTile {
  const smart = c.kind === 'smart';
  return {
    key: rommColKey(c),
    id: rommColId(c),
    name: c.name,
    covers: c.covers.slice(0, 4),
    one: c.covers.length === 1,
    star: c.is_favorite,
    smart,
    line: colTileLine(colCount(state, c, platforms), isOthers(state, c), c),
    sub: smart ? c.filter_summary : c.description,
    testId: `romm-collection-tile-${c.kind}-${c.id}`,
  };
}

/** Overview search: by name, or owner for someone else's. */
export function colMatches(state: RommColsState, c: RommCollection, query: string): boolean {
  const q = query.trim().toLowerCase();
  return q === '' || c.name.toLowerCase().includes(q) || (isOthers(state, c) && c.owner.toLowerCase().includes(q));
}

export function colsNoMatch(query: string): string {
  return `No collections match “${query.trim()}”`;
}

// ── Panels ───────────────────────────────────────────────────────────────

export type RommMode = 'desktop' | 'tv';
export type RommColAct = 'refresh' | 'retry' | 'open_romm';
export type RommColPanel = {
  tone: '' | 'err';
  title: string;
  body: string;
  actions: { label: string; act: RommColAct; primary: boolean }[];
  testId: string;
};

function failBody(host: string, mode: RommMode): string {
  return `GRID couldn’t reach ${host}. Check ${mode === 'tv' ? 'the' : 'your'} connection and try again.`;
}

/** The panel in place of the overview's tiles, or `null` while they show (or load). */
export function colsOverviewPanel(state: RommColsState, mode: RommMode, host: string): RommColPanel | null {
  const v = colsOverview(state);
  if (v === 'none') {
    return {
      tone: '',
      title: 'No collections yet',
      body:
        mode === 'tv'
          ? 'Collections are lists of games you make in RomM’s web app, on any device. Make one there and it shows here after a refresh.'
          : 'Collections are lists of games you make in RomM’s web app. Make one there and it shows here after a refresh.',
      actions:
        mode === 'tv'
          ? [{ label: 'Refresh', act: 'refresh', primary: true }]
          : [
              { label: 'Refresh', act: 'refresh', primary: true },
              { label: 'Open RomM', act: 'open_romm', primary: false },
            ],
      testId: 'romm-collections-none',
    };
  }
  if (v === 'fail') {
    return {
      tone: 'err',
      title: 'Couldn’t load your collections',
      body: failBody(host, mode),
      actions: [{ label: 'Retry', act: 'retry', primary: true }],
      testId: 'romm-collections-failed',
    };
  }
  return null;
}

// ── A collection ─────────────────────────────────────────────────────────

export const COL_SUB = 'RomM collection';

/** What a collection's grid shows. */
export type RommColState = 'loading' | 'fail' | 'empty' | 'nomatch' | 'grid';

export type RommColGrid = {
  state: RommColState;
  collection: RommCollection;
  others: boolean;
  /** The grid's items before the search (emulator files left out). */
  all: RommGridItem[];
  /** The grid's items after the search. */
  shown: RommGridItem[];
  installed: number;
  /** Emulator files in the collection ("1 not shown"). */
  hidden: number;
};

/**
 * A collection's view. `merged`: its games merged with the installed rows
 * (`platformGames`, server items only), emulator files already left out.
 */
export function colView(
  state: RommColsState,
  c: RommCollection,
  merged: readonly RommGridItem[],
  hidden: number,
  matches: (item: RommGridItem) => boolean,
): RommColGrid {
  const g = state.games[rommColId(c)];
  const all = g?.games ? [...merged] : [];
  const shown = all.filter(matches);
  let st: RommColState;
  if (!g || g.phase === 'loading') st = 'loading';
  else if (g.phase === 'error' || g.games === null) st = 'fail';
  else if (all.length === 0) st = 'empty';
  else if (shown.length === 0) st = 'nomatch';
  else st = 'grid';
  const installed = all.filter((i) => i.kind === 'server' && i.installed !== null).length;
  return { state: st, collection: c, others: isOthers(state, c), all, shown, installed, hidden: st === 'loading' || st === 'fail' ? 0 : hidden };
}

/** "5 games · 2 installed · by admin", "Loading…", "A RomM collection · by admin"; TV while searching: "2 of 5 games match". */
export function colCountLine(v: RommColGrid, searching = false): string {
  const by = v.others ? ` · by ${v.collection.owner}` : '';
  if (v.state === 'loading') return 'Loading…';
  if (v.state === 'fail') return `A RomM collection${by}`;
  if (searching) return `${v.shown.length} of ${plural(v.all.length, 'game')} match`;
  return `${plural(v.all.length, 'game')} · ${v.installed} installed${by}`;
}

/** The description line under the count (handmade only, not while loading or failed). */
export function colDescription(v: RommColGrid): string {
  if (v.collection.kind === 'smart' || v.state === 'loading' || v.state === 'fail') return '';
  return v.collection.description;
}

export type RommColChips = {
  /** "Smart · Rating 90 or higher", or `null`. */
  smart: { rule: string; title: string } | null;
  /** Your own public collection. */
  public: { title: string } | null;
  /** Emulator files left out: "1 not shown". */
  hidden: { text: string; title: string } | null;
};

export const SMART_CHIP_TITLE = 'RomM fills this collection from its rules. Change them in RomM’s web app.';
export const HIDDEN_CHIP_TITLE = 'Emulator files don’t show in collections. They’re in RomM › Emulators.';

export function colChips(v: RommColGrid, host: string): RommColChips {
  if (v.state === 'loading' || v.state === 'fail') return { smart: null, public: null, hidden: null };
  const c = v.collection;
  return {
    smart: c.kind === 'smart' ? { rule: c.filter_summary, title: SMART_CHIP_TITLE } : null,
    public: !v.others && c.is_public ? { title: `Other people on ${host} can see this collection. Change it in RomM’s web app.` } : null,
    hidden: v.hidden > 0 ? { text: `${v.hidden} not shown`, title: HIDDEN_CHIP_TITLE } : null,
  };
}

/** Backup all N…, Refresh, Select and Search only where the collection lists games. */
export function colHasGames(v: RommColGrid | null): boolean {
  return v !== null && (v.state === 'grid' || v.state === 'nomatch');
}

/** Refresh shows unless the collection is loading or failed (Retry is in the panel). */
export function colRefresh(v: RommColGrid): boolean {
  return v.state !== 'loading' && v.state !== 'fail';
}

/** The panel in place of the grid, or `null` (the grid, the loading line, or the no-match line). */
export function colPanel(v: RommColGrid, mode: RommMode, host: string): RommColPanel | null {
  const c = v.collection;
  if (v.state === 'fail') {
    return { tone: 'err', title: `Couldn’t load ${c.name}`, body: failBody(host, mode), actions: [{ label: 'Retry', act: 'retry', primary: true }], testId: 'romm-collection-failed' };
  }
  if (v.state !== 'empty') return null;
  const refresh = [{ label: 'Refresh', act: 'refresh' as const, primary: false }];
  if (c.kind === 'smart') {
    return {
      tone: '',
      title: `${c.name} has no games right now`,
      body: `RomM fills it from its rules: ${c.filter_summary}. Games show here when they match.`,
      actions: refresh,
      testId: 'romm-collection-smart-empty',
    };
  }
  return {
    tone: '',
    title: `${c.name} is empty`,
    body: v.others
      ? `${c.owner} hasn’t added games to it yet.`
      : mode === 'tv'
        ? 'Add games to it in RomM’s web app, on any device. They show here after a refresh.'
        : 'Add games to it in RomM’s web app. They show here after a refresh.',
    actions: refresh,
    testId: 'romm-collection-empty',
  };
}

/** "Loading Family night…". */
export function colLoading(name: string): string {
  return `Loading ${name}…`;
}

/** "No games in Family night match “fox”". */
export function colNoMatch(name: string, query: string): string {
  return `No games in ${name} match “${query.trim()}”`;
}

/** "Search Family night…" (desktop, folded) / "Search Family night" (TV keyboard). */
export function colSearchTitle(name: string): string {
  return `Search ${name}`;
}

// ── The selection ────────────────────────────────────────────────────────

/**
 * The selection after the collections changed: a collection that went
 * away (the list reloaded without it) → the overview. While the list is
 * loading for the first time, a collection key waits. Any other key stays.
 */
export function rommColsFallback(key: string, state: RommColsState): string {
  const v = parseRommColKey(key);
  if (v === null || v.kind === 'all') return key;
  if (state.phase === 'idle' || state.phase === 'loading') return key;
  if (state.phase === 'error') return ROMM_COLS_KEY;
  return findCollection(state, v.id) ? key : ROMM_COLS_KEY;
}
