// itch.io Collections (ItchStore README § Collections, TVItchStore README §
// Collections; prototype `itch.js` / `tvitch.js` "Collections"). Pure: the
// rail keys, the load state the UI reads (`stores/itchCollections.svelte.ts`
// keeps it), the rail rows, the overview tiles, a collection's view (its
// header, the "show games you don't own" switch, its panels) and every word
// both modes show. The desktop and TV mode render these.
//
// Hide rules are the itch.io library's: browser-only pages, pages that aren't
// games or tools, and pages only for other systems are hidden and counted in
// "N not shown"; tools show.
import type { DownloadEntry, ItchCollection, ItchCollectionGame, ItchCollectionGames, ItchCollectionsCode, StoreGame, StoreStatus } from '../api';
import type { StoreCount } from './rail';
import { agoText, plural } from './text';

// ── Keys ─────────────────────────────────────────────────────────────────

/** The overview's rail key (Library › itch.io › Collections). */
export const ITCH_COLS_KEY = 'store:itch:collections';
/** One collection's rail key. */
export type ItchColKey = `store:itch:collection:${number}`;
export function itchColKey(id: number): ItchColKey {
  return `store:itch:collection:${id}`;
}

/** What a rail key names: the overview, one collection, or neither. */
export type ItchColView = { kind: 'all' } | { kind: 'one'; id: number };
export function parseItchColKey(key: string | null | undefined): ItchColView | null {
  if (!key) return null;
  if (key === ITCH_COLS_KEY) return { kind: 'all' };
  const m = /^store:itch:collection:(\d+)$/.exec(key);
  return m ? { kind: 'one', id: Number(m[1]) } : null;
}
export function isItchColKey(key: string | null | undefined): boolean {
  return parseItchColKey(key) !== null;
}

/** The Collections row's fold in the shared `[ui] rail_closed` list (desktop and TV). Not listed: open. */
export const ITCH_COLS_FOLD = 'itch:collections';

/** itch.io's page of the person's collections (No collections yet › Open itch.io). */
export const ITCH_MY_COLLECTIONS_URL = 'https://itch.io/my-collections';
/** itch.io's API keys page (Settings › API keys), where a new key is made. */
export const ITCH_API_KEYS_URL = 'https://itch.io/user/settings/api-keys';

// ── The load state ───────────────────────────────────────────────────────

/** `needs_api_key`: a browser sign-in; `error`: the list didn't load. */
export type ItchColsPhase = 'idle' | 'loading' | 'ok' | 'needs_api_key' | 'not_connected' | 'error';
export type ItchColGames = { phase: 'loading' | 'ok' | 'error'; data: ItchCollectionGames | null; code: ItchCollectionsCode | ''; message: string };
export type ItchColsState = {
  phase: ItchColsPhase;
  collections: ItchCollection[];
  games: Record<number, ItchColGames>;
  /** When the list last loaded (unix seconds; `0` never). */
  refreshedAt: number;
  code: ItchCollectionsCode | '';
  message: string;
};

export function emptyItchCols(): ItchColsState {
  return { phase: 'idle', collections: [], games: {}, refreshedAt: 0, code: '', message: '' };
}

/** A refused collections command as GRID reads it: `{code, message}` (an `ItchCollectionsError`), or `other` with the text. */
export function itchCollectionsErrorOf(err: unknown): { code: ItchCollectionsCode; message: string } {
  const codes: readonly string[] = ['not_connected', 'needs_api_key', 'network', 'butler_failed', 'key_limited', 'other'];
  if (err && typeof err === 'object') {
    const o = err as { code?: unknown; message?: unknown };
    const code = typeof o.code === 'string' && codes.includes(o.code) ? (o.code as ItchCollectionsCode) : 'other';
    const message = typeof o.message === 'string' ? o.message : '';
    return { code, message };
  }
  return { code: 'other', message: typeof err === 'string' ? err : '' };
}

/** Alphabetical, like RomM's platforms (designer decision 15). */
export function sortCollections(list: readonly ItchCollection[]): ItchCollection[] {
  return [...list].sort((a, b) => a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }));
}

// ── Games and counts ─────────────────────────────────────────────────────

/** The games a collection's grid shows: what can install, plus paid games you don't own while the switch is on. */
export function shownColGames(games: readonly ItchCollectionGame[], showUnowned: boolean): ItchCollectionGame[] {
  return games.filter((g) => g.installable || showUnowned);
}

/** Paid games you don't own. */
export function unownedCount(games: readonly ItchCollectionGame[]): number {
  return games.filter((g) => !g.installable).length;
}

/** A collection game as it shows: the owned library's record when it has one (fresher installed state), else the collection's. */
export function colGameOf(entry: ItchCollectionGame, owned: StoreGame | null): StoreGame {
  return owned ?? entry.game;
}

/** The entry for `key` in any loaded collection (the owned one first), or `null`. */
export function findColEntry(state: ItchColsState, key: string): ItchCollectionGame | null {
  let hit: ItchCollectionGame | null = null;
  for (const c of Object.values(state.games)) {
    const e = c.data?.games.find((g) => g.game.key === key);
    if (e && (hit === null || (e.owned && !hit.owned))) hit = e;
  }
  return hit;
}

/** A free game you don't own and haven't installed: Details says it installs without buying it. */
export function freeToInstall(entry: ItchCollectionGame | null, game: StoreGame | null): boolean {
  return entry !== null && entry.free && !entry.owned && !(game?.installed ?? entry.game.installed);
}

export const ITCH_FREE_LINE = 'Free on itch.io · installs without buying it';

// ── The rail ─────────────────────────────────────────────────────────────

export type ItchColsRailRow = {
  key: string;
  label: string;
  /** `null`: no count (a browser sign-in). */
  count: StoreCount | null;
  testId: string;
  countTestId: string;
};

export type ItchColsRail = {
  /** The Collections row. */
  row: ItchColsRailRow & {
    /** The chevron that folds the nested collections (only while they're listed). */
    chevron: boolean;
    /** The nested list is open. */
    open: boolean;
    /** The overview is on show. */
    selected: boolean;
    /** Folded while one of its collections is open: the tooltip, and the selected fill. */
    holds: string | null;
  };
  /**
   * The collections nested under it, alphabetical: every known one (the
   * selection can stay on one while the list reloads). Drawn only while
   * `row.chevron && row.open`.
   */
  nested: (ItchColsRailRow & { id: number; selected: boolean })[];
};

/**
 * A collection's count: itch.io's `games_count` until its games are asked
 * for (they load only when it or the overview opens), then the games its
 * grid shows (follows the switch), a spinner while they load, `!` when they
 * didn't.
 */
export function colCount(state: ItchColsState, c: ItchCollection, showUnowned: boolean): StoreCount {
  const g = state.games[c.id];
  if (!g) return { kind: 'number', n: c.games_count };
  if (g.phase === 'loading' && g.data === null) return { kind: 'loading' };
  if (g.data === null) return { kind: 'attention' };
  return { kind: 'number', n: shownColGames(g.data.games, showUnowned).length };
}

/**
 * The Collections row and the collections under it, or `null` when itch.io
 * isn't connected (designer decision 14). Browser sign-in: no count, no
 * chevron, no nested rows; loading: a spinner; can't load: `!`.
 */
export function itchColsRail(
  status: StoreStatus | null,
  state: ItchColsState,
  showUnowned: boolean,
  open: boolean,
  selectedKey: string,
): ItchColsRail | null {
  if (status === null || status.connection !== 'connected') return null;
  const sel = parseItchColKey(selectedKey);
  const listed = state.phase === 'ok';
  let count: StoreCount | null;
  if (state.phase === 'needs_api_key' || state.phase === 'not_connected') count = null;
  else if (state.phase === 'loading' || state.phase === 'idle') count = { kind: 'loading' };
  else if (state.phase === 'error') count = { kind: 'attention' };
  else count = { kind: 'number', n: state.collections.length };
  const byId = new Map(state.collections.map((c) => [c.id, c]));
  // Known collections stay selectable while the list reloads; they're drawn only while listed and open.
  const known = listed || (state.phase === 'loading' && state.collections.length > 0);
  const held = sel?.kind === 'one' && known && (!open || !listed) ? byId.get(sel.id) : undefined;
  const nested =
    known
      ? sortCollections(state.collections).map((c) => ({
          key: itchColKey(c.id),
          id: c.id,
          label: c.title,
          count: colCount(state, c, showUnowned),
          testId: `library-rail-itch-collection-${c.id}`,
          countTestId: `library-rail-count-itch-collection-${c.id}`,
          selected: sel?.kind === 'one' && sel.id === c.id,
        }))
      : [];
  return {
    row: {
      key: ITCH_COLS_KEY,
      label: 'Collections',
      count,
      testId: 'library-rail-itch-collections',
      countTestId: 'library-rail-count-itch-collections',
      chevron: listed,
      open,
      selected: sel?.kind === 'all',
      holds: held ? itchColsHoldsTitle(held.title) : null,
    },
    nested,
  };
}

/** The folded Collections row holding the open collection: its tooltip. */
export function itchColsHoldsTitle(title: string): string {
  return `Showing Collections › ${title}`;
}

/** The chevron's accessible name. */
export function itchColsChevronLabel(open: boolean): string {
  return open ? 'Hide your collections' : 'Show your collections';
}

/**
 * The selection after the state changed: itch.io gone → its Installed; a
 * collection that can't show (browser sign-in, the list loading or failed,
 * a collection that went away) → the overview. Any other key stays.
 */
export function itchColsFallback(key: string, status: StoreStatus | null, state: ItchColsState): string {
  const v = parseItchColKey(key);
  if (v === null) return key;
  if (status === null || status.connection !== 'connected') return 'store:itch:installed';
  if (v.kind === 'all') return key;
  // A quiet reload keeps the list, so only a list that isn't there drops the collection.
  if (state.phase !== 'ok') return state.phase === 'loading' && state.collections.some((c) => c.id === v.id) ? key : ITCH_COLS_KEY;
  return state.collections.some((c) => c.id === v.id) ? key : ITCH_COLS_KEY;
}

// ── The overview ─────────────────────────────────────────────────────────

/** What the overview shows: the tiles, or a state in their place. */
export type ItchOverview = 'ok' | 'loading' | 'none' | 'browser' | 'fail';

export function itchOverview(state: ItchColsState): ItchOverview {
  switch (state.phase) {
    case 'ok':
      return state.collections.length === 0 ? 'none' : 'ok';
    case 'needs_api_key':
    case 'not_connected':
      return 'browser';
    case 'error':
      return 'fail';
    default:
      return 'loading';
  }
}

export const ITCH_COLS_TITLE = { title: 'itch.io', sub: 'Collections' };

/** "5 collections · updated 5 min ago", "Your collections · loading", "No collections · updated …", "Your collections on itch.io". */
export function itchOverviewCount(state: ItchColsState, now: number): string {
  const v = itchOverview(state);
  if (v === 'loading') return 'Your collections · loading';
  if (v === 'ok') return `${plural(state.collections.length, 'collection')} · updated ${agoText(state.refreshedAt, now)}`;
  if (v === 'none') return `No collections · updated ${agoText(state.refreshedAt, now)}`;
  return 'Your collections on itch.io';
}

/** Refresh shows while the list is listed (tiles, or none). */
export function itchOverviewRefresh(state: ItchColsState): boolean {
  const v = itchOverview(state);
  return v === 'ok' || v === 'none';
}

export type ItchTile = {
  id: number;
  key: string;
  title: string;
  /** The first four games' covers (collections have no image of their own); empty: the itch.io mark. */
  covers: string[];
  line: string;
  testId: string;
};

/** "4 games · 2 you don’t own · 3 not shown", each part only when it applies ("you don’t own" only while the switch is off). */
export function itchTileLine(shown: number, unowned: number, hidden: number, showUnowned: boolean): string {
  return `${plural(shown, 'game')}${!showUnowned && unowned > 0 ? ` · ${unowned} you don’t own` : ''}${hidden > 0 ? ` · ${hidden} not shown` : ''}`;
}

/** The overview's tiles, alphabetical. A collection still loading reads "Loading…"; one that failed, "Couldn’t load". */
export function itchTiles(state: ItchColsState, showUnowned: boolean): ItchTile[] {
  return sortCollections(state.collections).map((c) => {
    const g = state.games[c.id];
    const data = g?.data ?? null;
    const line =
      data === null
        ? g?.phase === 'error'
          ? 'Couldn’t load'
          : 'Loading…'
        : itchTileLine(shownColGames(data.games, showUnowned).length, unownedCount(data.games), data.hidden, showUnowned);
    return {
      id: c.id,
      key: itchColKey(c.id),
      title: c.title,
      covers: (data?.games ?? []).slice(0, 4).map((e) => e.game.cover),
      line,
      testId: `itch-collection-tile-${c.id}`,
    };
  });
}

// ── Panels ───────────────────────────────────────────────────────────────

export type ItchColAct = 'refresh' | 'retry' | 'use_key' | 'open_itch' | 'open_keys' | 'show_unowned';
export type ItchColPanel = {
  tone: '' | 'err';
  title: string;
  body: string;
  actions: { label: string; act: ItchColAct; primary: boolean }[];
  testId: string;
};

export type ItchMode = 'desktop' | 'tv';

const NETWORK_BODY: Record<ItchMode, string> = {
  desktop: 'GRID couldn’t reach itch.io. Check your connection and try again.',
  tv: 'GRID couldn’t reach itch.io. Check the connection and try again.',
};

/** The body of a load that failed: the network words, else GRID's own message for it. */
function failBody(code: ItchCollectionsCode | '', message: string, mode: ItchMode): string {
  return code === 'network' || code === '' || message.trim() === '' ? NETWORK_BODY[mode] : message;
}

/** itch.io refused the API key's scope: a limited key, which a new key from itch.io's API keys page fixes. Not an error tone: nothing is broken. */
function keyLimitedPanel(mode: ItchMode, testId: string): ItchColPanel {
  return {
    tone: '',
    title: 'This API key can’t read collections',
    body:
      mode === 'tv'
        ? 'itch.io limits some API keys, like ones the itch app or butler made. Make a new key on itch.io’s API keys page (Settings › API keys) and type it here with the on-screen keyboard. Your games and installs stay as they are.'
        : 'itch.io limits some API keys, like ones the itch app or butler made. Make a new key on itch.io’s API keys page and use it here. Your games and installs stay as they are.',
    actions:
      mode === 'tv'
        ? [{ label: 'Use a new API key', act: 'use_key', primary: true }]
        : [
            { label: 'Use a new API key', act: 'use_key', primary: true },
            { label: 'Open API keys page', act: 'open_keys', primary: false },
          ],
    testId,
  };
}

/** The panel in place of the tiles, or `null` while they show (or load). */
export function itchOverviewPanel(state: ItchColsState, mode: ItchMode): ItchColPanel | null {
  const v = itchOverview(state);
  if (v === 'browser') {
    return {
      tone: '',
      title: 'Collections need an API key',
      body:
        mode === 'tv'
          ? 'You signed in to itch.io in the browser, and itch.io shares collections only with an API key. Switch to an API key to see your collections here; you type it with the on-screen keyboard. Your games and installs stay as they are.'
          : 'You signed in to itch.io in your browser, and itch.io shares collections only with an API key. Switch to an API key to see your collections here. Your games and installs stay as they are.',
      actions: [{ label: 'Use an API key', act: 'use_key', primary: true }],
      testId: 'itch-collections-needs-key',
    };
  }
  if (v === 'none') {
    return {
      tone: '',
      title: 'No collections yet',
      body:
        mode === 'tv'
          ? 'Collections are lists of games you make on itch.io, on any device. Make one there and it shows here after a refresh.'
          : 'Collections are lists of games you make on itch.io. Make one there and it shows here after a refresh.',
      actions:
        mode === 'tv'
          ? [{ label: 'Refresh', act: 'refresh', primary: true }]
          : [
              { label: 'Refresh', act: 'refresh', primary: true },
              { label: 'Open itch.io', act: 'open_itch', primary: false },
            ],
      testId: 'itch-collections-none',
    };
  }
  if (v === 'fail') {
    if (state.code === 'key_limited') return keyLimitedPanel(mode, 'itch-collections-key-limited');
    return {
      tone: 'err',
      title: 'Couldn’t load your collections',
      body: failBody(state.code, state.message, mode),
      actions: [{ label: 'Retry', act: 'retry', primary: true }],
      testId: 'itch-collections-failed',
    };
  }
  return null;
}

export const ITCH_COLS_LOADING = 'Loading your itch.io collections…';

// ── A collection ─────────────────────────────────────────────────────────

/** What a collection's grid shows. */
export type ItchColState = 'loading' | 'fail' | 'empty' | 'nongames' | 'unowned_only' | 'nomatch' | 'grid';

export type ItchColGrid = {
  state: ItchColState;
  title: string;
  /** Every game GRID lists (before the switch and the search). */
  all: ItchCollectionGame[];
  /** The grid's games (the switch, then the search). */
  shown: ItchCollectionGame[];
  /** The switch's games before the search. */
  switched: ItchCollectionGame[];
  unowned: number;
  hidden: number;
};

/** A collection's view: its games through the switch and the search, and which state replaces the grid. */
export function itchColView(
  collection: ItchCollection,
  games: ItchColGames | undefined,
  showUnowned: boolean,
  matches: (g: ItchCollectionGame) => boolean,
): ItchColGrid {
  const data = games?.data ?? null;
  const all = data?.games ?? [];
  const switched = shownColGames(all, showUnowned);
  const shown = switched.filter(matches);
  const hidden = data?.hidden ?? 0;
  const unowned = unownedCount(all);
  let state: ItchColState;
  if (data === null) state = games?.phase === 'error' ? 'fail' : 'loading';
  else if (games?.phase === 'loading') state = 'loading';
  else if (all.length === 0) state = hidden > 0 ? 'nongames' : 'empty';
  else if (switched.length === 0) state = 'unowned_only';
  else if (shown.length === 0) state = 'nomatch';
  else state = 'grid';
  return { state, title: collection.title, all, shown, switched, unowned, hidden };
}

export const ITCH_COL_SUB = 'itch.io collection';

/** "4 games you can install · updated 5 min ago" (switch off), "6 games · 2 you don’t own · updated …" (on), "Loading…", "An itch.io collection". */
export function itchColCount(v: ItchColGrid, showUnowned: boolean, refreshedAt: number, now: number): string {
  if (v.state === 'loading') return 'Loading…';
  if (v.state === 'fail') return 'An itch.io collection';
  const ago = `updated ${agoText(refreshedAt, now)}`;
  if (showUnowned) return `${plural(v.switched.length, 'game')}${v.unowned > 0 ? ` · ${v.unowned} you don’t own` : ''} · ${ago}`;
  return `${plural(v.switched.length, 'game')} you can install · ${ago}`;
}

/** The collection's "3 not shown" chip (not a link, designer decision 20), or `null`. */
export function itchColHiddenChip(v: ItchColGrid): { text: string; title: string } | null {
  if (v.hidden === 0 || v.state === 'loading' || v.state === 'fail') return null;
  return { text: `${v.hidden} not shown`, title: ITCH_COL_NOT_SHOWN };
}

/** The chip's tooltip. Tools show (the itch.io library's hide rules). */
export const ITCH_COL_NOT_SHOWN =
  'Browser games (HTML5, Flash), games only for other systems, and assets, books and soundtracks don’t show. GRID lists only games and tools it can install.';

/** Refresh shows unless the collection is loading or failed (Retry is in the panel). */
export function itchColRefresh(v: ItchColGrid): boolean {
  return v.state !== 'loading' && v.state !== 'fail';
}

/** The panel in place of the grid, or `null` (the grid, the loading line, or the no-match line). */
export function itchColPanel(v: ItchColGrid, games: ItchColGames | undefined, mode: ItchMode): ItchColPanel | null {
  const t = v.title;
  switch (v.state) {
    case 'fail':
      if (games?.code === 'key_limited') return keyLimitedPanel(mode, 'itch-collection-key-limited');
      return {
        tone: 'err',
        title: `Couldn’t load ${t}`,
        body: failBody(games?.code ?? '', games?.message ?? '', mode),
        actions: [{ label: 'Retry', act: 'retry', primary: true }],
        testId: 'itch-collection-failed',
      };
    case 'empty':
      return {
        tone: '',
        title: `${t} is empty`,
        body: mode === 'tv' ? 'Add games to it on itch.io, on any device. They show here after a refresh.' : 'Add games to it on itch.io. They show here after a refresh.',
        actions: [{ label: 'Refresh', act: 'refresh', primary: false }],
        testId: 'itch-collection-empty',
      };
    case 'nongames':
      return {
        tone: '',
        title: `No games in ${t}`,
        body: `It holds ${plural(v.hidden, 'item')} that aren’t games GRID can install, like assets or books.`,
        actions: [],
        testId: 'itch-collection-nongames',
      };
    case 'unowned_only': {
      const them = v.unowned === 1 ? 'it' : 'them';
      return {
        tone: '',
        title: 'No games here you can install',
        body:
          mode === 'tv'
            ? `${t} has ${plural(v.unowned, 'game')} you don’t own. Press (LT) to show ${them} and buy on itch.io.`
            : `${t} has ${plural(v.unowned, 'game')} you don’t own. Turn on Show games you don’t own to see ${them} and buy on itch.io.`,
        actions: [{ label: 'Show games you don’t own', act: 'show_unowned', primary: true }],
        testId: 'itch-collection-unowned-only',
      };
    }
    default:
      return null;
  }
}

/** "Loading Cozy picks…". */
export function itchColLoading(title: string): string {
  return `Loading ${title}…`;
}

/** "No games in Cozy picks match “fox”". */
export function itchColNoMatch(title: string, query: string): string {
  return `No games in ${title} match “${query.trim()}”`;
}

/** The game matches the search (by title). */
export function colGameMatches(g: ItchCollectionGame, query: string): boolean {
  const q = query.trim().toLowerCase();
  return q === '' || g.game.title.toLowerCase().includes(q);
}

// ── The switch ───────────────────────────────────────────────────────────

export const ITCH_UNOWNED_SWITCH = {
  label: 'Show games you don’t own',
  title: 'Paid games in this collection that you don’t own. They can’t install; Buy on itch.io opens their page.',
};

/** TV: LT's hint, its card and the header chip. */
export const ITCH_UNOWNED_TV = {
  hint: (on: boolean) => (on ? 'Hide games you don’t own' : 'Show games you don’t own'),
  card: (on: boolean) => (on ? 'Showing games you don’t own' : 'Hiding games you don’t own'),
  chip: 'Games you don’t own: ',
  value: (on: boolean) => (on ? 'Shown' : 'Hidden'),
};

/** LT and Y work in a collection that lists games (not the overview, an empty collection, or while it loads or failed). */
export function itchColControls(v: ItchColGrid | null): boolean {
  return v !== null && v.state !== 'loading' && v.state !== 'fail' && v.state !== 'empty' && v.state !== 'nongames';
}

// ── Cards ────────────────────────────────────────────────────────────────

export const ITCH_BUY = 'Buy on itch.io';

/** The cover's own tag: NOT OWNED (a paid game you don't own), FREE (a free game you don't own, not installed and no job), or none. */
export function colTag(entry: ItchCollectionGame, game: StoreGame, job: DownloadEntry | null): 'NOT OWNED' | 'FREE' | null {
  if (!entry.installable) return 'NOT OWNED';
  if (entry.free && !entry.owned && !game.installed && job === null) return 'FREE';
  return null;
}

/** "Opens Lumen Drift on itch.io in your browser" (desktop, ItchStore README), "… in the browser…" with "It opens over TV mode." (TV). */
export function itchBuyCard(title: string, mode: ItchMode): { text: string; sub?: string } {
  return mode === 'tv'
    ? { text: `Opening ${title} on itch.io in the browser…`, sub: 'It opens over TV mode.' }
    : { text: `Opens ${title} on itch.io in your browser` };
}

// ── Switching to an API key ──────────────────────────────────────────────

/** The key form's extra line on the connected card. */
export const ITCH_KEY_FOR_COLLECTIONS = 'With an API key, GRID can show your itch.io collections. Your games and installs stay as they are.';
/** The card's "Use an API key" button (browser sign-in only) and the overview note's. */
export const ITCH_USE_KEY_SHORT = 'Use an API key';
/** TV: the itch.io page's row while signed in with the browser. */
export const ITCH_USE_KEY_ROW_SUB = 'Collections need an API key. Your games and installs stay as they are.';
/** Accepted over a browser sign-in. */
export const ITCH_KEY_SWITCHED = 'itch.io now uses your API key';
export const ITCH_KEY_SWITCHED_TV_SUB = 'Your collections show in the Library.';

/** Signed in with the browser and connected: the card offers Use an API key. */
export function itchCanSwitchToKey(status: StoreStatus | null): boolean {
  return status !== null && status.connection === 'connected' && status.itch?.signed_in_with === 'browser';
}
