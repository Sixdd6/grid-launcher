// RomM's collections and the Platforms overview's covers, for every screen
// (RommStorefront / TVRommStorefront README § RomM › Platforms and
// Collections). Desktop and TV mode read it; `followRommCollections` is
// called by each Library whenever RomM's connection or server changes: the
// list loads on connect (and on a connect to another server), once the
// Library's first grid has drawn (`deferLoad`; at once when a RomM
// Collections view is on screen), and clears on a disconnect, as the
// platform list does. A collection's games load when it opens; Refresh /
// Retry load again with the loading state.
import { api } from '../api';
import { deferLoad, type DeferredLoad } from './collectionsLoad';
import { emptyRommCols, findCollection, rommColId, sortPublic, type RommColsState } from '../romm/collections';

const state = $state<RommColsState>(emptyRommCols());
/** The Platforms overview tiles' covers, by platform id (loaded once per connection). */
const covers = $state<{ byId: Record<number, string[]> }>({ byId: {} });

/** Bumped on every list load and on a reset: a slower, older answer is dropped. */
let listGen = 0;
const gameGen = new Map<string, number>();
/** The server the state belongs to (`''`: not connected). */
let following = '';
const coversAsked = new Set<number>();
/** Each collection's games load in flight (TV waits on it to put focus in the grid). */
const inflight = new Map<string, Promise<void>>();
/** Collections whose games loaded before the list last reloaded: they load again when they next show. */
const stale = new Set<string>();
/** The list's load on connect, waiting for the Library's first grid to draw. */
let deferred: DeferredLoad | null = null;
/** RomM's Collections overview or one collection is on screen (`setRommColsView`). */
let onScreen: { kind: 'all' } | { kind: 'one'; id: string } | null = null;

const now = () => Math.floor(Date.now() / 1000);

export const rommCols = {
  get state(): RommColsState {
    return state;
  },
  /** A platform's first covers (empty until they load, or when it has none). */
  covers(platformId: number): string[] {
    return covers.byId[platformId] ?? [];
  },
};

function reset(): void {
  listGen++;
  deferred?.cancel();
  deferred = null;
  stale.clear();
  gameGen.clear();
  inflight.clear();
  Object.assign(state, emptyRommCols());
  covers.byId = {};
  coversAsked.clear();
}

/** Loads one collection's games ("Loading …" while it does). */
export function loadRommCollection(id: string): Promise<void> {
  const p = loadOne(id).finally(() => {
    if (inflight.get(id) === p) inflight.delete(id);
  });
  inflight.set(id, p);
  return p;
}

/** Settles once the collection's games load in flight (at once when none is). */
export function whenRommCollection(id: string): Promise<void> {
  return inflight.get(id) ?? Promise.resolve();
}

async function loadOne(id: string): Promise<void> {
  const c = findCollection(state, id);
  if (c === null) return;
  const gen = (gameGen.get(id) ?? 0) + 1;
  gameGen.set(id, gen);
  stale.delete(id);
  state.games[id] = { phase: 'loading', games: null };
  try {
    const games = await api.rommCollectionGames(c.kind, c.id);
    if (gameGen.get(id) !== gen) return;
    state.games[id] = { phase: 'ok', games };
  } catch {
    if (gameGen.get(id) !== gen) return;
    state.games[id] = { phase: 'error', games: null };
  }
}

/** A collection on show: its games load the first time, or again when the list reloaded since. */
export function ensureRommCollection(id: string): void {
  const g = state.games[id];
  if (g === undefined || (stale.has(id) && !inflight.has(id))) void loadRommCollection(id);
}

/** Loads the list (the overview and the rail show the loading state). */
export async function loadRommCollections(): Promise<void> {
  const gen = ++listGen;
  deferred?.cancel();
  deferred = null;
  state.phase = 'loading';
  try {
    const answer = await api.rommCollections();
    if (gen !== listGen) return;
    if (answer.state !== 'ok') {
      Object.assign(state, emptyRommCols());
      return;
    }
    state.own = answer.own;
    state.public = sortPublic(answer.public);
    state.phase = 'ok';
    state.refreshedAt = now();
    // Collections that went away drop their games; the one on screen loads
    // again, the others when they next show.
    const ids = new Set([...answer.own, ...answer.public].map(rommColId));
    for (const id of Object.keys(state.games)) {
      if (!ids.has(id)) delete state.games[id];
      else if (onScreen?.kind === 'one' && onScreen.id === id) void loadRommCollection(id);
      else stale.add(id);
    }
  } catch {
    if (gen !== listGen) return;
    state.phase = 'error';
    state.own = [];
    state.public = [];
    state.games = {};
    stale.clear();
  }
}

/** Refresh / Retry in a collection: its games again. */
export function refreshRommCollection(id: string): Promise<void> {
  return loadRommCollection(id);
}

/**
 * Follows RomM's connection: connected to `server` loads the list (once per
 * connection); anything else clears it. Either Library may call it.
 */
export function followRommCollections(connected: boolean, server: string): void {
  const next = connected ? server : '';
  if (next === following) return;
  following = next;
  reset();
  if (next === '') return;
  // The loading state shows meanwhile, as it would while the list loads.
  state.phase = 'loading';
  deferred = deferLoad(() => {
    deferred = null;
    void loadRommCollections();
  });
  if (onScreen !== null) deferred.flush();
}

/** RomM's Collections overview or one collection is on screen (or neither): a list load still waiting runs now. */
export function setRommColsView(next: { kind: 'all' } | { kind: 'one'; id: string } | null): void {
  onScreen = next;
  if (next !== null) deferred?.flush();
}

/** The Platforms overview: the covers of the platforms not asked yet. */
export function ensurePlatformCovers(platformIds: readonly number[]): void {
  if (following === '') return;
  const todo = platformIds.filter((id) => !coversAsked.has(id));
  if (todo.length === 0) return;
  for (const id of todo) coversAsked.add(id);
  const gen = listGen;
  api
    .rommPlatformCovers([...todo])
    .then((list) => {
      if (gen !== listGen) return;
      const next = { ...covers.byId };
      for (const p of list) next[p.platform_id] = p.covers;
      covers.byId = next;
    })
    .catch(() => {
      // No covers: the tiles show the RomM mark. Asked again on the next connection.
    });
}

/** Tests only. */
export function resetRommColsForTest(): void {
  following = '';
  onScreen = null;
  reset();
}
