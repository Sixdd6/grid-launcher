// Steam's and GOG's collections for every screen (GameStores / TVStores
// README § Collections: Steam and GOG): one read per store answers every
// collection and the hidden games. Desktop and TV mode read it;
// `followStoreCollections` starts a store's the first time a Library shows
// its Collections row, once the Library's first grid has drawn (`deferLoad`;
// at once when a Collections view is on screen). It reloads quietly (the last
// answer stays on screen; the same answer changes nothing) once per settled
// burst of store activity (`stores-changed`: Steam's files changed, GOG's
// owned list refreshed with its tags), and loudly on Refresh, Retry and
// Check again.
import { api } from '../api';
import {
  colsShown,
  emptyStoreCols,
  storeColsFromAnswer,
  storeCollectionsErrorOf,
  type ColsSource,
  type StoreColsState,
} from '../gamestores/storeCollections';
import { deferLoad, hiddenReloadNeeded, sameAnswer, type DeferredLoad } from './collectionsLoad';
import { gameStores, onStoresActivity, refreshLibrary } from './gameStores.svelte';

const states = $state<Record<ColsSource, StoreColsState>>({ steam: emptyStoreCols(), gog: emptyStoreCols() });

/** Bumped on every load: a slower, older answer is dropped. */
const gens: Record<ColsSource, number> = { steam: 0, gog: 0 };
/** GOG's Refresh waits for the owned list (and its tags) to reload before reading again. */
const waitingOwned: Record<ColsSource, { seenLoading: boolean; before: number; timer: ReturnType<typeof setTimeout> } | null> = { steam: null, gog: null };
let started = false;
/** Each store's first read, waiting for the Library's first grid to draw. */
const deferred: Record<ColsSource, DeferredLoad | null> = { steam: null, gog: null };
/** The hidden list that last made the library reload (once per disagreement; `null`: they agree). */
const hiddenAsked: Record<ColsSource, string | null> = { steam: null, gog: null };
/** A quiet read runs; `again`: activity came meanwhile, so one more follows it. */
const quietRunning: Record<ColsSource, boolean> = { steam: false, gog: false };
const quietAgain: Record<ColsSource, boolean> = { steam: false, gog: false };

const now = () => Math.floor(Date.now() / 1000);

export const storeCols = {
  state(source: ColsSource): StoreColsState {
    return states[source];
  },
};

/** Reads a store's collections. `quiet`: what is on screen stays while it reads, and a failure keeps it. */
export async function loadStoreCollections(source: ColsSource, opts: { quiet?: boolean } = {}): Promise<void> {
  const gen = ++gens[source];
  deferred[source]?.cancel();
  deferred[source] = null;
  const st = states[source];
  if (!colsShown(gameStores.status(source))) {
    // Nothing to read while the store can't list games; the row is gone.
    if (st.phase !== 'idle') states[source] = emptyStoreCols();
    return;
  }
  const quiet = opts.quiet && st.phase === 'ok';
  if (!quiet) {
    st.phase = 'loading';
    st.code = '';
    st.message = '';
  }
  try {
    const answer = await api.storeCollections(source);
    if (gen !== gens[source]) return;
    const next = storeColsFromAnswer(answer, now());
    const cur = states[source];
    // The same answer again: only "updated" moves (nothing else redraws).
    if (cur.phase === 'ok' && next.phase === 'ok' && sameAnswer(cur.collections, next.collections) && sameAnswer(cur.hiddenKeys, next.hiddenKeys)) {
      cur.refreshedAt = next.refreshedAt;
    } else states[source] = next;
    // Hidden in the store since the library last loaded (Steam's file has no
    // event; GOG's tags came with a refresh): the library follows, so every
    // list leaves the game out at once. Once per disagreement: a library that
    // still disagrees after it reloaded doesn't reload again.
    if (answer.state === 'ok') {
      const check = hiddenReloadNeeded(answer.hidden_keys, gameStores.hiddenKeys(source), hiddenAsked[source]);
      hiddenAsked[source] = check.next;
      if (check.reload) void refreshLibrary(source);
    }
  } catch (err) {
    if (gen !== gens[source]) return;
    if (quiet) return; // the list on screen stays
    const why = storeCollectionsErrorOf(err);
    states[source] = { ...emptyStoreCols(), phase: 'error', code: why.code, message: why.message, refreshedAt: st.refreshedAt };
  }
}

/**
 * Refresh, Retry and Check again: the loading state, then a fresh read
 * (`quiet`: a collection's Refresh, the list stays on screen).
 * GOG's tags come with its owned list, so GOG refreshes that first and
 * reads once it has reloaded (`stores-changed`).
 */
export async function refreshStoreCollections(source: ColsSource, opts: { quiet?: boolean } = {}): Promise<void> {
  // A collection's Refresh keeps it on screen (one read covers every
  // collection, so a loud one would drop back to the overview).
  if (opts.quiet && states[source].phase === 'ok') {
    if (source === 'gog') await api.storeRefresh('gog').catch(() => {});
    return loadStoreCollections(source, { quiet: true });
  }
  if (source !== 'gog') return loadStoreCollections(source);
  const st = states.gog;
  gens.gog++;
  st.phase = 'loading';
  st.code = '';
  st.message = '';
  const before = gameStores.status('gog')?.refreshed_at ?? 0;
  if (waitingOwned.gog) clearTimeout(waitingOwned.gog.timer);
  // Read anyway if the refresh never reports back.
  waitingOwned.gog = { seenLoading: false, before, timer: setTimeout(() => finishWait('gog'), 15_000) };
  try {
    await api.storeRefresh('gog');
  } catch {
    finishWait('gog');
  }
}

function finishWait(source: ColsSource): void {
  const w = waitingOwned[source];
  if (!w) return;
  clearTimeout(w.timer);
  waitingOwned[source] = null;
  void loadStoreCollections(source);
}

/** One quiet read at a time; activity during one asks for one more after it. */
function quietRead(source: ColsSource): void {
  if (quietRunning[source]) {
    quietAgain[source] = true;
    return;
  }
  quietRunning[source] = true;
  void loadStoreCollections(source, { quiet: states[source].phase === 'ok' }).finally(() => {
    quietRunning[source] = false;
    if (quietAgain[source]) {
      quietAgain[source] = false;
      quietRead(source);
    }
  });
}

/** Store activity: a waiting Refresh reads once the owned list is back; else a quiet reload. */
function onActivity(source: ColsSource): void {
  const status = gameStores.status(source);
  if (!colsShown(status)) {
    gens[source]++;
    deferred[source]?.cancel();
    deferred[source] = null;
    hiddenAsked[source] = null;
    const pending = waitingOwned[source];
    if (pending) {
      clearTimeout(pending.timer);
      waitingOwned[source] = null;
    }
    if (states[source].phase !== 'idle') states[source] = emptyStoreCols();
    return;
  }
  const w = waitingOwned[source];
  if (w) {
    if (status?.owned === 'loading') {
      w.seenLoading = true;
      return;
    }
    // Done: it was seen loading, or its list is newer than when Refresh was pressed.
    if (w.seenLoading || (status?.refreshed_at ?? 0) > w.before || status?.owned === 'error') finishWait(source);
    return;
  }
  // Not read yet: the first read is still to come, and reads the store as it is then.
  if (deferred[source]?.pending || states[source].phase === 'idle') return;
  quietRead(source);
}

/**
 * Starts (once) following store activity, and reads a store's collections
 * the first time its Collections row can show. Either shell calls it
 * whenever a store's status changes.
 */
export function followStoreCollections(source: ColsSource): void {
  if (!started) {
    started = true;
    onStoresActivity(() => {
      onActivity('steam');
      onActivity('gog');
    });
  }
  const shown = colsShown(gameStores.status(source));
  const phase = states[source].phase;
  if (!shown) {
    deferred[source]?.cancel();
    deferred[source] = null;
    hiddenAsked[source] = null;
    if (phase !== 'idle') {
      gens[source]++;
      states[source] = emptyStoreCols();
    }
    return;
  }
  if (phase === 'idle' && !deferred[source]?.pending) {
    // The loading state shows meanwhile, as it would while the read runs.
    states[source].phase = 'loading';
    deferred[source] = deferLoad(() => {
      deferred[source] = null;
      void loadStoreCollections(source);
    });
    if (onScreen[source]) deferred[source]?.flush();
  }
}

/** The stores whose Collections (or one of them) are on screen. */
const onScreen: Record<ColsSource, boolean> = { steam: false, gog: false };

/** A store's Collections view is on screen (or not): a first read still waiting runs now. */
export function setStoreColsView(source: ColsSource, shown: boolean): void {
  onScreen[source] = shown;
  if (shown) deferred[source]?.flush();
}

/** Tests only. */
export function resetStoreColsForTest(): void {
  for (const source of ['steam', 'gog'] as const) {
    gens[source]++;
    deferred[source]?.cancel();
    deferred[source] = null;
    hiddenAsked[source] = null;
    quietRunning[source] = false;
    quietAgain[source] = false;
    onScreen[source] = false;
    const w = waitingOwned[source];
    if (w) clearTimeout(w.timer);
    waitingOwned[source] = null;
    states[source] = emptyStoreCols();
  }
  started = false;
}
