// Steam and GOG Collections, and their Hidden games (GameStores README §
// Collections: Steam and GOG; TVStores README § Collections: Steam and GOG;
// prototype `store_col.js` / `tvstore_col.js`). Pure: the rail keys, the load
// state the UI reads (`stores/storeCollections.svelte.ts` keeps it), the
// Collections row and its nested rows, the overview's tiles and panels, a
// collection's header, chips and panels, the "N hidden" chip and every word
// both modes show. The desktop and TV mode render these.
//
// One read (Steam's collections file, or GOG's tag list) covers every
// collection, so only the overview has loading and failure states
// (designer decision 35). Members are only games GRID lists for the store;
// the rest count as "N not shown" (decision 37). A hidden game shows only in
// Hidden games (decision 29); `gameStores` leaves it out of every other list.
import type { StoreCollection, StoreCollections, StoreCollectionsCode, StoreGame, StoreStatus } from '../api';
import { availBlock, type StoreCount, type StorePart } from './rail';
import { steamClientMissing } from './steam';
import { agoText, plural } from './text';

/** The stores with collections here (itch.io has its own, `itchCollections.ts`). */
export type ColsSource = 'steam' | 'gog';
export const COLS_SOURCES: readonly ColsSource[] = ['gog', 'steam'];

export function isColsSource(source: string): source is ColsSource {
  return source === 'steam' || source === 'gog';
}

/** The backend's id for Hidden games, in both stores. */
export const HIDDEN_ID = 'hidden';

// ── Keys ─────────────────────────────────────────────────────────────────

/** The overview's rail key (Library › Steam › Collections). */
export function storeColsKey(source: ColsSource): string {
  return `store:${source}:collections`;
}

/** One collection's rail key. The store's id is opaque, so it is encoded. */
export function storeColKey(source: ColsSource, id: string): string {
  return `store:${source}:collection:${encodeURIComponent(id)}`;
}

/** Hidden games' rail key. */
export function storeHiddenKey(source: ColsSource): string {
  return storeColKey(source, HIDDEN_ID);
}

/** What a rail key names: a store's overview, one of its collections, or neither. */
export type StoreColView = { source: ColsSource; kind: 'all' } | { source: ColsSource; kind: 'one'; id: string };

export function parseStoreColKey(key: string | null | undefined): StoreColView | null {
  if (!key) return null;
  const all = /^store:(steam|gog):collections$/.exec(key);
  if (all) return { source: all[1] as ColsSource, kind: 'all' };
  const one = /^store:(steam|gog):collection:(.+)$/.exec(key);
  if (!one) return null;
  let id: string;
  try {
    id = decodeURIComponent(one[2]);
  } catch {
    return null;
  }
  return { source: one[1] as ColsSource, kind: 'one', id };
}

/** The Collections row's fold in the shared `[ui] rail_closed` list (desktop and TV). Not listed: open. */
export function storeColsFold(source: ColsSource): 'steam:collections' | 'gog:collections' {
  return source === 'steam' ? 'steam:collections' : 'gog:collections';
}

// ── The load state ───────────────────────────────────────────────────────

/** `not_found`: Steam's client or the account's files aren't on this computer; `error`: the read failed. */
export type StoreColsPhase = 'idle' | 'loading' | 'ok' | 'not_connected' | 'not_found' | 'error';
export type StoreColsState = {
  phase: StoreColsPhase;
  /** The backend's list: Favorites / tags / handmade / dynamic in order, Hidden games last (absent when nothing is hidden). */
  collections: StoreCollection[];
  hiddenKeys: string[];
  /** When the list last loaded (unix seconds; `0` never). */
  refreshedAt: number;
  code: StoreCollectionsCode | '';
  message: string;
};

export function emptyStoreCols(): StoreColsState {
  return { phase: 'idle', collections: [], hiddenKeys: [], refreshedAt: 0, code: '', message: '' };
}

/** The state after an answer. */
export function storeColsFromAnswer(answer: StoreCollections, at: number): StoreColsState {
  return {
    phase: answer.state,
    collections: answer.state === 'ok' ? answer.collections : [],
    hiddenKeys: answer.state === 'ok' ? answer.hidden_keys : [],
    refreshedAt: at,
    code: '',
    message: '',
  };
}

/** A refused `storeCollections` as GRID reads it: `{code, message}`, else `unreadable` with the text. */
export function storeCollectionsErrorOf(err: unknown): { code: StoreCollectionsCode; message: string } {
  const codes: readonly string[] = ['unreadable', 'network', 'login_expired', 'unsupported'];
  if (err && typeof err === 'object') {
    const o = err as { code?: unknown; message?: unknown };
    const code = typeof o.code === 'string' && codes.includes(o.code) ? (o.code as StoreCollectionsCode) : 'unreadable';
    return { code, message: typeof o.message === 'string' ? o.message : '' };
  }
  return { code: 'unreadable', message: typeof err === 'string' ? err : '' };
}

/** The store's own collections (not Hidden games). */
export function ownCollections(state: StoreColsState): StoreCollection[] {
  return state.collections.filter((c) => c.kind !== 'hidden');
}

/** Hidden games as a collection: the backend's, else an empty one (a refresh emptied it while you were on it). */
export function hiddenCollection(state: StoreColsState): StoreCollection {
  return state.collections.find((c) => c.kind === 'hidden') ?? { id: HIDDEN_ID, name: 'Hidden games', kind: 'hidden', game_keys: [], not_shown: 0 };
}

/** The collection with `id`, Hidden games included (always there while the list is read). */
export function findStoreCollection(state: StoreColsState, id: string): StoreCollection | null {
  const c = state.collections.find((x) => x.id === id);
  if (c) return c;
  return id === HIDDEN_ID && state.phase === 'ok' ? hiddenCollection(state) : null;
}

/** A collection's games GRID lists, in its order. */
export function colGames(c: StoreCollection, gameOf: (key: string) => StoreGame | null): StoreGame[] {
  return c.game_keys.flatMap((k) => {
    const g = gameOf(k);
    return g ? [g] : [];
  });
}

// ── What the store shows ─────────────────────────────────────────────────

/** The Collections row shows while the store can list your games: connected, Available not blocked (decision 26). */
export function colsShown(status: StoreStatus | null): boolean {
  if (status === null || status.connection !== 'connected') return false;
  const b = availBlock(status);
  return b === '' || b === 'loading';
}

/**
 * What the overview shows: the tiles (`ok`), no collections (`none`), no
 * collections but hidden games (`nonehid`), Steam not installed
 * (`noclient`), the account never signed in to Steam here (`nosignin`),
 * the read failed (`fail`), or the read (or the owned list) runs.
 */
export type StoreColsOverview = 'ok' | 'loading' | 'none' | 'nonehid' | 'noclient' | 'nosignin' | 'fail';

export function storeColsOverview(source: ColsSource, status: StoreStatus | null, state: StoreColsState): StoreColsOverview {
  if (source === 'steam' && steamClientMissing(status)) return 'noclient';
  if (status !== null && availBlock(status) === 'loading') return 'loading';
  switch (state.phase) {
    case 'ok': {
      if (ownCollections(state).length > 0) return 'ok';
      return state.collections.some((c) => c.kind === 'hidden') ? 'nonehid' : 'none';
    }
    case 'not_found':
      return source === 'steam' ? 'nosignin' : 'fail';
    case 'error':
      return 'fail';
    default:
      return 'loading';
  }
}

/** The list is read: tiles, none, or none with hidden games. */
export function colsReady(v: StoreColsOverview): boolean {
  return v === 'ok' || v === 'none' || v === 'nonehid';
}

// ── The rail ─────────────────────────────────────────────────────────────

export type StoreColsRailRow = {
  key: string;
  label: string;
  count: StoreCount;
  testId: string;
  countTestId: string;
};

export type StoreColsNested = StoreColsRailRow & {
  id: string;
  selected: boolean;
  /** Steam's Favorites' star, a dynamic one's funnel, Hidden games' eye-off. */
  marks: { star: boolean; smart: boolean; hidden: boolean };
  /** The hairline above Hidden games (none when it is the only row). */
  separator: boolean;
};

export type StoreColsRail = {
  source: ColsSource;
  row: StoreColsRailRow & {
    /** The chevron that folds the nested rows (only while there are some). */
    chevron: boolean;
    open: boolean;
    /** The overview is on show. */
    selected: boolean;
    /** Folded (or not listed) while one of its collections is open: the tooltip, and the selected fill. */
    holds: string | null;
    /** The open collection's name while it holds. */
    heldName: string | null;
  };
  /** The nested rows, drawn only while `row.chevron && row.open`. */
  nested: StoreColsNested[];
};

/** A test id part for a collection id (`uc-7f3a9c`, `5001`, `hidden`). */
export function colTestPart(id: string): string {
  return id.replace(/[^A-Za-z0-9_-]+/g, '-');
}

/** The Collections row's tooltip while it holds the open collection. */
export function colsHoldsTitle(name: string): string {
  return `Showing Collections › ${name}`;
}

/** The chevron's accessible name. */
export function storeColsChevronLabel(source: ColsSource, open: boolean): string {
  return `${open ? 'Hide' : 'Show'} your ${source === 'steam' ? 'Steam' : 'GOG'} collections`;
}

/** The marks' tooltips. */
export const DYNAMIC_MARK_TITLE = 'Dynamic: Steam fills it from its filters';
export const FAVORITES_MARK_TITLE = 'Favorites';
export const HIDDEN_MARK_TITLE = 'Hidden games';

/**
 * The Collections row and the rows nested under it, or `null` while the
 * store can't list your games. Counts: the row counts collections (not
 * Hidden games, decision 27); a nested row, the games its grid shows.
 * Hidden games shows only while games are hidden, or while it is on show
 * (a refresh that empties it leaves the row until you go elsewhere).
 */
export function storeColsRail(
  source: ColsSource,
  status: StoreStatus | null,
  state: StoreColsState,
  open: boolean,
  selectedKey: string,
  gameOf: (key: string) => StoreGame | null,
): StoreColsRail | null {
  if (!colsShown(status)) return null;
  const v = storeColsOverview(source, status, state);
  const sel = parseStoreColKey(selectedKey);
  const mine = sel !== null && sel.source === source ? sel : null;
  const ready = colsReady(v);
  const own = ready ? ownCollections(state) : [];
  const onHidden = mine?.kind === 'one' && mine.id === HIDDEN_ID;
  const hidden = ready && (state.collections.some((c) => c.kind === 'hidden') || onHidden) ? hiddenCollection(state) : null;
  const list = hidden ? [...own, hidden] : own;
  const count: StoreCount =
    v === 'loading' ? { kind: 'loading' } : !ready ? { kind: 'attention' } : { kind: 'number', n: own.length };
  const chevron = list.length > 0;
  const openColl = mine?.kind === 'one' ? (list.find((c) => c.id === mine.id) ?? null) : null;
  const held = openColl !== null && (!open || !chevron);
  const prefix = `library-rail-${source}-collection`;
  const nested: StoreColsNested[] = list.map((c) => ({
    key: storeColKey(source, c.id),
    id: c.id,
    label: c.name,
    count: { kind: 'number', n: colGames(c, gameOf).length },
    testId: `${prefix}-${colTestPart(c.id)}`,
    countTestId: `library-rail-count-${source}-collection-${colTestPart(c.id)}`,
    selected: mine?.kind === 'one' && mine.id === c.id,
    marks: { star: c.kind === 'favorites', smart: c.kind === 'dynamic', hidden: c.kind === 'hidden' },
    separator: c.kind === 'hidden' && own.length > 0,
  }));
  return {
    source,
    row: {
      key: storeColsKey(source),
      label: 'Collections',
      count,
      testId: `library-rail-${source}-collections`,
      countTestId: `library-rail-count-${source}-collections`,
      chevron,
      open,
      selected: mine?.kind === 'all',
      holds: held && openColl ? colsHoldsTitle(openColl.name) : null,
      heldName: held && openColl ? openColl.name : null,
    },
    nested,
  };
}

/**
 * The selection after the state changed: the store can't list games →
 * its Installed; a collection that can't show (the read runs or failed,
 * the collection went away) → the overview. Hidden games stays while the
 * list is read, even empty. Any other key stays.
 */
export function storeColsFallback(key: string, status: StoreStatus | null, state: StoreColsState): string {
  const v = parseStoreColKey(key);
  if (v === null) return key;
  if (!colsShown(status)) return `store:${v.source}:installed`;
  if (v.kind === 'all') return key;
  const ov = storeColsOverview(v.source, status, state);
  if (!colsReady(ov)) return storeColsKey(v.source);
  return findStoreCollection(state, v.id) !== null ? key : storeColsKey(v.source);
}

// ── Words ────────────────────────────────────────────────────────────────

export type ColsMode = 'desktop' | 'tv';

const WORDS = {
  steam: {
    name: 'Steam',
    where: 'in Steam',
    kind: 'Steam collection',
    open: 'Open Steam',
    unhide: 'To unhide one, use Manage › Remove from Hidden in Steam.',
  },
  gog: {
    name: 'GOG',
    where: 'on GOG.com',
    kind: 'GOG tag',
    open: 'Open GOG.com',
    unhide: 'To unhide one, use Unhide on the game in your GOG.com library.',
  },
} as const;

/** "Steam" / "GOG". */
export function colsStoreName(source: ColsSource): string {
  return WORDS[source].name;
}

/** The desktop card after Open Steam / Open GOG.com; TV adds "It opens over TV mode.". */
export function openLibraryCard(source: ColsSource, mode: ColsMode): { text: string; sub?: string } {
  if (mode === 'tv') {
    return {
      text: source === 'steam' ? 'Opening Steam…' : 'Opening your GOG.com library in the browser…',
      sub: 'It opens over TV mode.',
    };
  }
  return { text: source === 'steam' ? 'Opens Steam’s Library' : 'Opens your library on GOG.com in your browser' };
}

/** GOG's one line under the tiles (GOG Galaxy's tags can't be read). */
export const GOG_GALAXY_LINE = 'GRID shows the tags you set on GOG.com. GOG Galaxy’s tags stay in the Galaxy app.';

/** The "N not shown" chip's tooltip. */
export function notShownTitle(source: ColsSource): string {
  return source === 'steam'
    ? 'Non-Steam shortcuts (like the ones Steam ROM Manager adds), apps that aren’t games you own and hidden games don’t show. GRID lists only Steam games you own here.'
    : 'Games that aren’t in your GOG library here and hidden games don’t show. GRID lists only GOG games you own here.';
}

/** The Dynamic chip's tooltip and the collection's description line. */
export const DYNAMIC_LINE = 'Steam fills this collection from its filters. Change them in Steam.';

// ── The overview ─────────────────────────────────────────────────────────

/** "Steam · Collections". */
export function colsOverviewTitle(source: ColsSource): { title: string; sub: string } {
  return { title: WORDS[source].name, sub: 'Collections' };
}

/**
 * "7 collections · 2 hidden games" (Steam), "5 collections · 1 hidden game ·
 * updated 5 min ago" (GOG: a network read, decision 36), "No collections",
 * "Your collections · reading / loading", "Your collections in Steam".
 */
export function colsOverviewCount(source: ColsSource, v: StoreColsOverview, state: StoreColsState, updatedAt: number, now: number): string {
  if (v === 'loading') return `Your collections · ${source === 'steam' ? 'reading' : 'loading'}`;
  if (!colsReady(v)) return `Your collections ${WORDS[source].where}`;
  const own = ownCollections(state).length;
  const hid = hiddenCollection(state).game_keys.length;
  const upd = source === 'gog' ? ` · updated ${agoText(updatedAt, now)}` : '';
  return `${own > 0 ? plural(own, 'collection') : 'No collections'}${hid > 0 ? ` · ${plural(hid, 'hidden game')}` : ''}${upd}`;
}

/** Refresh shows in the header while the list is read (the panels carry Check again / Retry). */
export function colsOverviewRefresh(v: StoreColsOverview): boolean {
  return colsReady(v);
}

/** "Reading your Steam collections…" / "Loading your GOG.com tags…". */
export function colsLoadingLine(source: ColsSource): string {
  return source === 'steam' ? 'Reading your Steam collections…' : 'Loading your GOG.com tags…';
}

export type StoreColAct = 'refresh' | 'retry' | 'recheck' | 'open_store';
export type StoreColPanel = {
  tone: '' | 'err';
  title: string;
  body: string;
  actions: { label: string; act: StoreColAct; primary: boolean }[];
  testId: string;
};

/** The panel in place of the tiles, or `null` (tiles, the loading line, or none-with-hidden's note and tile). */
export function colsOverviewPanel(source: ColsSource, v: StoreColsOverview, status: StoreStatus | null, mode: ColsMode): StoreColPanel | null {
  const pc = mode === 'tv' ? 'this PC' : 'this computer';
  const account = status?.username?.trim() || 'your Steam account';
  switch (v) {
    case 'none': {
      const any = mode === 'tv' ? ', on any device' : '';
      const body =
        source === 'steam'
          ? `Collections are lists of games you make in Steam’s Library${any}. Make one there, or mark a game as a favorite, and it shows here after a refresh.`
          : `GRID shows the tags you set on GOG.com as collections. Tag a game in your GOG.com library${any}, and it shows here after a refresh. GOG Galaxy’s tags stay in the Galaxy app.`;
      return {
        tone: '',
        title: 'No collections yet',
        body: mode === 'tv' ? body : body.replace('library, and', 'library and'),
        // TV: only Refresh (TVStores decision 8).
        actions:
          mode === 'tv'
            ? [{ label: 'Refresh', act: 'refresh', primary: true }]
            : [
                { label: 'Refresh', act: 'refresh', primary: true },
                { label: WORDS[source].open, act: 'open_store', primary: false },
              ],
        testId: `${source}-collections-none`,
      };
    }
    case 'noclient':
      return {
        tone: '',
        title: 'Steam isn’t installed',
        body: `GRID reads your collections from the Steam client on ${pc}. Install Steam and sign in once, then ${mode === 'tv' ? 'press Check again' : 'check again'}.`,
        actions: [{ label: 'Check again', act: 'recheck', primary: true }],
        testId: 'steam-collections-noclient',
      };
    case 'nosignin':
      return {
        tone: '',
        title: `Sign in to Steam on ${pc}`,
        body: `GRID reads your collections from Steam’s files on ${pc}, and ${account} hasn’t signed in to Steam here yet. Sign in to Steam as ${account}, then ${mode === 'tv' ? 'press Check again' : 'check again'}.`,
        actions: [
          { label: 'Check again', act: 'refresh', primary: true },
          { label: 'Open Steam', act: 'open_store', primary: false },
        ],
        testId: 'steam-collections-nosignin',
      };
    case 'fail':
      return source === 'steam'
        ? {
            tone: 'err',
            title: 'Couldn’t read your Steam collections',
            body: `GRID couldn’t read Steam’s collections file on ${pc}. Steam may be saving it right now. Try again in a moment.`,
            actions: [{ label: 'Retry', act: 'retry', primary: true }],
            testId: 'steam-collections-failed',
          }
        : {
            tone: 'err',
            title: 'Couldn’t load your collections',
            body: `GRID couldn’t reach GOG.com. Check ${mode === 'tv' ? 'the' : 'your'} connection and try again.`,
            actions: [{ label: 'Retry', act: 'retry', primary: true }],
            testId: 'gog-collections-failed',
          };
    default:
      return null;
  }
}

/** No collections, some games hidden: the muted line above the Hidden games tile. */
export function colsNoneHidLine(source: ColsSource, mode: ColsMode): string {
  const any = mode === 'tv' ? ', on any device,' : '';
  return source === 'steam'
    ? `No collections yet. Make one in Steam’s Library${any} and it shows here after a refresh.`
    : `No collections yet. Tag a game in your GOG.com library${any} and it shows here after a refresh.`;
}

export type StoreColTile = {
  id: string;
  key: string;
  name: string;
  /** The first four games' covers; empty: the store's mark. */
  covers: string[];
  star: boolean;
  dynamic: boolean;
  hidden: boolean;
  /** "3 games · 2 installed · 2 not shown", "No games"; a dynamic one's starts with the Dynamic mark (`dynamic`). */
  line: string;
  /** "Steam fills it from its filters." / "Hidden in Steam. Shown only here." */
  sub: string;
  testId: string;
};

/** "3 games · 2 installed · 2 not shown", "No games · 24 not shown". */
export function colLine(games: readonly StoreGame[], notShown: number): string {
  const inst = games.filter((g) => g.installed).length;
  return `${games.length > 0 ? `${plural(games.length, 'game')} · ${inst} installed` : 'No games'}${notShown > 0 ? ` · ${notShown} not shown` : ''}`;
}

function tileOf(source: ColsSource, c: StoreCollection, gameOf: (key: string) => StoreGame | null): StoreColTile {
  const games = colGames(c, gameOf);
  const hidden = c.kind === 'hidden';
  return {
    id: c.id,
    key: storeColKey(source, c.id),
    name: c.name,
    covers: games.slice(0, 4).map((g) => g.cover),
    star: c.kind === 'favorites',
    dynamic: c.kind === 'dynamic',
    hidden,
    line: colLine(games, hidden ? 0 : (c.not_shown ?? 0)),
    sub: hidden ? `Hidden ${WORDS[source].where}. Shown only here.` : c.kind === 'dynamic' ? 'Steam fills it from its filters.' : '',
    testId: `${source}-collection-tile-${colTestPart(c.id)}`,
  };
}

/** The overview's tiles (search by name), and Hidden games' tile last, apart. */
export function colsTiles(
  source: ColsSource,
  state: StoreColsState,
  gameOf: (key: string) => StoreGame | null,
  query: string,
): { tiles: StoreColTile[]; hidden: StoreColTile | null } {
  const q = query.trim().toLowerCase();
  const hit = (c: StoreCollection) => q === '' || c.name.toLowerCase().includes(q);
  const hid = state.collections.find((c) => c.kind === 'hidden');
  return {
    tiles: ownCollections(state)
      .filter(hit)
      .map((c) => tileOf(source, c, gameOf)),
    hidden: hid && hit(hid) ? tileOf(source, hid, gameOf) : null,
  };
}

/** "No collections match “zzz”". */
export function colsNoMatch(query: string): string {
  return `No collections match “${query.trim()}”`;
}

// ── A collection ─────────────────────────────────────────────────────────

export type StoreColState = 'grid' | 'empty' | 'dynamic_empty' | 'unlisted_only' | 'hidden_empty' | 'nomatch';

export type StoreColGrid = {
  state: StoreColState;
  collection: StoreCollection;
  /** Every game GRID lists, in the collection's order. */
  all: StoreGame[];
  /** The grid's games (the search). */
  shown: StoreGame[];
  notShown: number;
};

/** The game matches the search (by title). */
export function colGameMatches(g: StoreGame, query: string): boolean {
  const q = query.trim().toLowerCase();
  return q === '' || g.title.toLowerCase().includes(q);
}

/** A collection's view: its games through the search, and which state replaces the grid. */
export function storeColView(c: StoreCollection, gameOf: (key: string) => StoreGame | null, query: string): StoreColGrid {
  const all = colGames(c, gameOf);
  const shown = all.filter((g) => colGameMatches(g, query));
  const notShown = c.kind === 'hidden' ? 0 : (c.not_shown ?? 0);
  let state: StoreColState;
  if (all.length === 0) {
    if (c.kind === 'hidden') state = 'hidden_empty';
    else if (c.kind === 'dynamic') state = 'dynamic_empty';
    else if (notShown > 0) state = 'unlisted_only';
    else state = 'empty';
  } else if (shown.length === 0) state = 'nomatch';
  else state = 'grid';
  return { state, collection: c, all, shown, notShown };
}

/** "Cozy evenings · Steam collection", "BACKLOG · GOG tag", "Hidden games · Steam". */
export function colTitle(source: ColsSource, c: StoreCollection): { title: string; sub: string; star: boolean } {
  return { title: c.name, sub: c.kind === 'hidden' ? WORDS[source].name : WORDS[source].kind, star: c.kind === 'favorites' };
}

/** "3 games · 1 installed" (GOG adds "· updated 5 min ago"); "No games". */
export function colCount(source: ColsSource, v: StoreColGrid, updatedAt: number, now: number): string {
  const inst = v.all.filter((g) => g.installed).length;
  const base = v.all.length > 0 ? `${plural(v.all.length, 'game')} · ${inst} installed` : 'No games';
  return source === 'gog' ? `${base} · updated ${agoText(updatedAt, now)}` : base;
}

/** "1 of 3 games match" (TV, while searching). */
export function colMatchCount(v: StoreColGrid): string {
  return `${v.shown.length} of ${plural(v.all.length, 'game')} match`;
}

/** The description line under the count: how to unhide (Hidden games), or Steam's filters (dynamic). */
export function colDescription(source: ColsSource, c: StoreCollection): string {
  if (c.kind === 'hidden') return `Hidden ${WORDS[source].where}. They don’t show anywhere else in GRID. ${WORDS[source].unhide}`;
  if (c.kind === 'dynamic') return DYNAMIC_LINE;
  return '';
}

/** The header's chips and buttons: Dynamic, "2 not shown", Open Steam / Open GOG.com (Hidden games), Refresh. */
export function colChips(source: ColsSource, v: StoreColGrid): { dynamic: boolean; notShown: string | null; open: string | null } {
  return {
    dynamic: v.collection.kind === 'dynamic',
    notShown: v.notShown > 0 ? `${v.notShown} not shown` : null,
    open: v.collection.kind === 'hidden' ? WORDS[source].open : null,
  };
}

/** The panel in place of the grid, or `null` (the grid, or the no-match line). */
export function colPanel(source: ColsSource, v: StoreColGrid, mode: ColsMode): StoreColPanel | null {
  const n = v.collection.name;
  const any = mode === 'tv' ? ', on any device' : '';
  const refresh = [{ label: 'Refresh', act: 'refresh' as const, primary: false }];
  switch (v.state) {
    case 'empty':
      return {
        tone: '',
        title: `${n} is empty`,
        body:
          source === 'steam'
            ? `Add games to it in Steam’s Library${any}. They show here after a refresh.`
            : `Tag games with it in your GOG.com library${any}. They show here after a refresh.`,
        actions: refresh,
        testId: `${source}-collection-empty`,
      };
    case 'dynamic_empty':
      return {
        tone: '',
        title: `${n} has no games right now`,
        body: 'Steam fills it from its filters. Games show here when they match.',
        actions: refresh,
        testId: `${source}-collection-dynamic-empty`,
      };
    case 'unlisted_only':
      return {
        tone: '',
        title: `No games in ${n}`,
        body:
          source === 'steam'
            ? `It holds ${plural(v.notShown, 'item')} GRID doesn’t list here, like non-Steam shortcuts that Steam ROM Manager adds. GRID shows only Steam games you own.`
            : `It holds ${plural(v.notShown, 'item')} GRID doesn’t list here, like hidden games. GRID shows only GOG games you own.`,
        actions: [],
        testId: `${source}-collection-unlisted`,
      };
    case 'hidden_empty':
      return {
        tone: '',
        title: 'No hidden games',
        body: `Games you hide ${WORDS[source].where} show here, and nowhere else in GRID.`,
        actions: refresh,
        testId: `${source}-hidden-empty`,
      };
    default:
      return null;
  }
}

/** "No games in Cozy evenings match “zzz”", "No hidden games match “zzz”". */
export function colNoMatch(c: StoreCollection, query: string): string {
  return c.kind === 'hidden' ? `No hidden games match “${query.trim()}”` : `No games in ${c.name} match “${query.trim()}”`;
}

/** The desktop search's placeholder. */
export function colsSearchPlaceholder(c: StoreCollection | null): string {
  if (c === null) return 'Search collections…';
  return c.kind === 'hidden' ? 'Search hidden games…' : `Search ${c.name}…`;
}

/** TV: Y works in a collection that lists games (not the overview, an empty collection). */
export function colSearchable(v: StoreColGrid | null): boolean {
  return v !== null && (v.state === 'grid' || v.state === 'nomatch');
}

// ── Hidden games elsewhere ───────────────────────────────────────────────

/**
 * The "1 hidden" chip on a store's Installed or Available header (decision
 * 30): that list's hidden games (installed ones in Installed, the rest in
 * Available), or `null` when there are none.
 */
export function hiddenChip(source: ColsSource, part: StorePart, hidden: readonly StoreGame[]): { text: string; title: string } | null {
  const n = hidden.filter((g) => (part === 'installed' ? g.installed : !g.installed)).length;
  if (n === 0) return null;
  return { text: `${n} hidden`, title: `Games you hid ${WORDS[source].where} don’t show here. Open Hidden games to see them.` };
}

/** Details' first line for a hidden game. */
export function hiddenDetailsLine(source: ColsSource): string {
  return `Hidden ${WORDS[source].where} · shows only in Collections › Hidden games`;
}
