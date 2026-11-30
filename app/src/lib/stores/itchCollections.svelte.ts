// itch.io's collections for every screen (ItchStore / TVItchStore README §
// Collections): the list, each collection's games, and when they last loaded.
// Desktop and TV mode read it; `ensureItchCollections` starts it the first
// time a Library shows itch.io connected. The list loads once the Library's
// first grid has drawn (`deferLoad`); a collection's games load only while it
// or the overview is on screen (`setItchColsView`), two at a time, so the
// Library's grids never wait on them. Every settled burst of store activity
// (`stores-changed`, an install that ended) reloads the list quietly (no
// spinner, the last answer stays on screen) and the games on screen; the
// others load again when they next show. Refresh / Retry ask itch.io itself
// (`fresh`) and show the loading state.
import { api, type ItchCollectionGame, type StoreGame } from '../api';
import {
  emptyItchCols,
  findColEntry,
  itchCollectionsErrorOf,
  type ItchColGames,
  type ItchColsState,
} from '../gamestores/itchCollections';
import { deferLoad, GAMES_AT_ONCE, itchIdsToLoad, runLimited, sameAnswer, type DeferredLoad } from './collectionsLoad';
import { gameStores, onStoresActivity } from './gameStores.svelte';

const state = $state<ItchColsState>(emptyItchCols());

/** Bumped on every list load: a slower, older answer is dropped. */
let listGen = 0;
const gameGen = new Map<number, number>();
let started = false;
/** The collections view on screen (its games load), or `null`. */
let view: { kind: 'all' } | { kind: 'one'; id: number } | null = null;
/** Collections whose games loaded before the list last reloaded: they load again when they next show. */
const stale = new Set<number>();
/** The first list load, waiting for the Library's first grid to draw. */
let deferred: DeferredLoad | null = null;
/** A quiet reload runs; `quietAgain`: activity came meanwhile, so one more follows it. */
let quietRunning = false;
let quietAgain = false;

const now = () => Math.floor(Date.now() / 1000);

export const itchCols = {
  get state(): ItchColsState {
    return state;
  },
  games(id: number): ItchColGames | undefined {
    return state.games[id];
  },
  /** The entry for a game key in any loaded collection (Details' Free line, the install of a game the owned list lacks). */
  entry(key: string): ItchCollectionGame | null {
    return findColEntry(state, key);
  },
  /** A collection game the owned library doesn't have. */
  game(key: string): StoreGame | null {
    return findColEntry(state, key)?.game ?? null;
  },
};

/** Any store game by key: the owned libraries first, then itch.io's collections. */
export function anyStoreGame(key: string): StoreGame | null {
  return gameStores.game(key) ?? itchCols.game(key);
}

function itchConnected(): boolean {
  return gameStores.status('itch')?.connection === 'connected';
}

/**
 * Loads one collection's games. `quiet`: keeps what is on screen while it
 * loads; else the collection shows "Loading …".
 */
export async function loadItchCollection(id: number, opts: { fresh?: boolean; quiet?: boolean } = {}): Promise<void> {
  const gen = (gameGen.get(id) ?? 0) + 1;
  gameGen.set(id, gen);
  stale.delete(id);
  const before = state.games[id];
  if (!opts.quiet || before === undefined) state.games[id] = { phase: 'loading', data: opts.quiet ? (before?.data ?? null) : null, code: '', message: '' };
  try {
    const data = await api.itchCollectionGames(id, opts.fresh ?? false);
    if (gameGen.get(id) !== gen) return;
    // The same games again: what is on screen stays as it is (nothing redraws).
    const cur = state.games[id];
    if (cur?.phase === 'ok' && sameAnswer(cur.data, data)) return;
    state.games[id] = { phase: 'ok', data, code: '', message: '' };
  } catch (err) {
    if (gameGen.get(id) !== gen) return;
    const why = itchCollectionsErrorOf(err);
    // A quiet reload that fails keeps the games it had.
    if (opts.quiet && before?.data) state.games[id] = { ...before, phase: 'ok' };
    else state.games[id] = { phase: 'error', data: null, code: why.code, message: why.message };
  }
}

/** Loads the games on screen that haven't loaded since the list did, two at a time. */
function loadOnScreen(opts: { fresh?: boolean; quiet?: boolean } = {}): Promise<void> {
  if (state.phase !== 'ok') return Promise.resolve();
  const ids = itchIdsToLoad(
    view,
    state.collections.map((c) => c.id),
    state.games,
    stale,
  );
  return runLimited(ids, GAMES_AT_ONCE, (id) => loadItchCollection(id, { fresh: opts.fresh, quiet: opts.quiet || state.games[id]?.data != null }));
}

/**
 * Loads the list, then the games of what is on screen (the open collection,
 * or the overview's tiles); the other collections' games load again when
 * they next show. `fresh` asks itch.io rather than butler's cache.
 */
export async function loadItchCollections(opts: { fresh?: boolean; quiet?: boolean } = {}): Promise<void> {
  const gen = ++listGen;
  deferred?.cancel();
  deferred = null;
  if (!itchConnected()) {
    Object.assign(state, emptyItchCols(), { phase: 'not_connected' });
    stale.clear();
    return;
  }
  const quiet = opts.quiet && (state.phase === 'ok' || state.phase === 'needs_api_key');
  if (!quiet) {
    state.phase = 'loading';
    state.code = '';
    state.message = '';
  }
  try {
    const answer = await api.itchCollections();
    if (gen !== listGen) return;
    // The same list again keeps the rows as they are (nothing redraws).
    if (!sameAnswer(state.collections, answer.collections)) state.collections = answer.collections;
    state.phase = answer.state === 'ok' ? 'ok' : answer.state;
    state.code = '';
    state.message = '';
    state.refreshedAt = now();
    if (answer.state !== 'ok') {
      state.games = {};
      stale.clear();
      return;
    }
    // Collections that went away drop their games; the rest load again when they show.
    const ids = new Set(answer.collections.map((c) => c.id));
    for (const id of Object.keys(state.games).map(Number)) {
      if (!ids.has(id)) {
        delete state.games[id];
        stale.delete(id);
      } else stale.add(id);
    }
    await loadOnScreen({ fresh: opts.fresh, quiet });
  } catch (err) {
    if (gen !== listGen) return;
    const why = itchCollectionsErrorOf(err);
    if (quiet) return; // the list on screen stays
    state.phase = why.code === 'needs_api_key' ? 'needs_api_key' : why.code === 'not_connected' ? 'not_connected' : 'error';
    state.code = why.code;
    state.message = why.message;
    state.collections = [];
    state.games = {};
    stale.clear();
  }
}

/** Refresh / Retry on the overview: the list and the overview's collections, from itch.io. */
export function refreshItchCollections(): Promise<void> {
  return loadItchCollections({ fresh: true });
}

/** Refresh / Retry in a collection: its games, from itch.io. */
export function refreshItchCollection(id: number): Promise<void> {
  state.refreshedAt = now();
  return loadItchCollection(id, { fresh: true });
}

/** Store activity: one quiet reload at a time; activity during one asks for one more after it. */
function quietReload(): void {
  if (quietRunning) {
    quietAgain = true;
    return;
  }
  quietRunning = true;
  void loadItchCollections({ quiet: true }).finally(() => {
    quietRunning = false;
    if (quietAgain) {
      quietAgain = false;
      quietReload();
    }
  });
}

function clearAll(): void {
  listGen++;
  deferred?.cancel();
  deferred = null;
  stale.clear();
  Object.assign(state, emptyItchCols(), { phase: 'not_connected' });
}

/**
 * Starts the collections once (either shell may call it) while itch.io is
 * connected, and follows store activity from then on: a sign-in, a switch to
 * an API key or a finished install reloads quietly; a disconnect clears.
 * The first list load waits for the Library's first grid (the loading state
 * shows meanwhile), unless a collections view is on screen already.
 */
export function ensureItchCollections(): void {
  if (!itchConnected()) {
    if (state.phase !== 'idle' && state.phase !== 'not_connected') clearAll();
    return;
  }
  if (!started) {
    started = true;
    onStoresActivity(() => {
      if (!itchConnected()) {
        clearAll();
        return;
      }
      // The first load is still to come: it reads the list as it is then.
      if (deferred?.pending) return;
      quietReload();
    });
  }
  if (state.phase === 'idle' || state.phase === 'not_connected') {
    listGen++;
    state.phase = 'loading';
    state.code = '';
    state.message = '';
    deferred?.cancel();
    deferred = deferLoad(() => {
      deferred = null;
      void loadItchCollections();
    });
    if (view !== null) deferred.flush();
  }
}

/**
 * What of itch.io's collections is on screen: the overview, one collection,
 * or none. The overview loads its tiles' games (two at a time), a collection
 * its own; only those not loaded since the list last did.
 */
export function setItchColsView(next: { kind: 'all' } | { kind: 'one'; id: number } | null): void {
  view = next;
  if (next === null) return;
  // The list hasn't loaded yet: it loads now, and the view's games after it.
  if (deferred?.pending) {
    deferred.flush();
    return;
  }
  void loadOnScreen();
}

/** Tests only. */
export function resetItchColsForTest(): void {
  clearAll();
  Object.assign(state, emptyItchCols());
  view = null;
  quietRunning = false;
  quietAgain = false;
  started = false;
  gameGen.clear();
}
