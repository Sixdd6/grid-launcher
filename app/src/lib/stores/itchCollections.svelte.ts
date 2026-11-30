// itch.io's collections for every screen (ItchStore / TVItchStore README §
// Collections): the list, each collection's games, and when they last loaded.
// Desktop and TV mode read it; `ensureItchCollections` starts it the first
// time a Library shows itch.io connected. It reloads quietly (no spinner,
// the last answer stays on screen) on every settled burst of store activity
// (`stores-changed`, an install that ended), and from itch.io itself
// (`fresh`) on Refresh / Retry, which show the loading state.
import { api, type ItchCollectionGame, type StoreGame } from '../api';
import {
  emptyItchCols,
  findColEntry,
  itchCollectionsErrorOf,
  type ItchColGames,
  type ItchColsState,
} from '../gamestores/itchCollections';
import { gameStores, onStoresActivity } from './gameStores.svelte';

const state = $state<ItchColsState>(emptyItchCols());

/** Bumped on every list load: a slower, older answer is dropped. */
let listGen = 0;
const gameGen = new Map<number, number>();
let started = false;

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
  const before = state.games[id];
  if (!opts.quiet || before === undefined) state.games[id] = { phase: 'loading', data: opts.quiet ? (before?.data ?? null) : null, code: '', message: '' };
  try {
    const data = await api.itchCollectionGames(id, opts.fresh ?? false);
    if (gameGen.get(id) !== gen) return;
    state.games[id] = { phase: 'ok', data, code: '', message: '' };
  } catch (err) {
    if (gameGen.get(id) !== gen) return;
    const why = itchCollectionsErrorOf(err);
    // A quiet reload that fails keeps the games it had.
    if (opts.quiet && before?.data) state.games[id] = { ...before, phase: 'ok' };
    else state.games[id] = { phase: 'error', data: null, code: why.code, message: why.message };
  }
}

/**
 * Loads the list, then every collection's games (the rail counts and the
 * overview's tiles read them). `fresh` asks itch.io rather than butler's
 * cache, for the list and each collection.
 */
export async function loadItchCollections(opts: { fresh?: boolean; quiet?: boolean } = {}): Promise<void> {
  const gen = ++listGen;
  if (!itchConnected()) {
    Object.assign(state, emptyItchCols(), { phase: 'not_connected' });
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
    state.collections = answer.collections;
    state.phase = answer.state === 'ok' ? 'ok' : answer.state;
    state.code = '';
    state.message = '';
    state.refreshedAt = now();
    if (answer.state !== 'ok') {
      state.games = {};
      return;
    }
    // Collections that went away drop their games.
    const ids = new Set(answer.collections.map((c) => c.id));
    for (const id of Object.keys(state.games).map(Number)) if (!ids.has(id)) delete state.games[id];
    await Promise.all(answer.collections.map((c) => loadItchCollection(c.id, { fresh: opts.fresh, quiet: quiet || state.games[c.id]?.data != null })));
  } catch (err) {
    if (gen !== listGen) return;
    const why = itchCollectionsErrorOf(err);
    if (quiet) return; // the list on screen stays
    state.phase = why.code === 'needs_api_key' ? 'needs_api_key' : why.code === 'not_connected' ? 'not_connected' : 'error';
    state.code = why.code;
    state.message = why.message;
    state.collections = [];
    state.games = {};
  }
}

/** Refresh / Retry on the overview: the list and every collection, from itch.io. */
export function refreshItchCollections(): Promise<void> {
  return loadItchCollections({ fresh: true });
}

/** Refresh / Retry in a collection: its games, from itch.io. */
export function refreshItchCollection(id: number): Promise<void> {
  state.refreshedAt = now();
  return loadItchCollection(id, { fresh: true });
}

/**
 * Starts the collections once (either shell may call it) while itch.io is
 * connected, and follows store activity from then on: a sign-in, a switch to
 * an API key or a finished install reloads quietly; a disconnect clears.
 */
export function ensureItchCollections(): void {
  if (!itchConnected()) {
    if (state.phase !== 'idle' && state.phase !== 'not_connected') Object.assign(state, emptyItchCols(), { phase: 'not_connected' });
    return;
  }
  if (!started) {
    started = true;
    onStoresActivity(() => {
      if (!itchConnected()) {
        listGen++;
        Object.assign(state, emptyItchCols(), { phase: 'not_connected' });
        return;
      }
      void loadItchCollections({ quiet: true });
    });
  }
  if (state.phase === 'idle' || state.phase === 'not_connected') void loadItchCollections();
}
