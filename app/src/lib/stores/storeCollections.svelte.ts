// Steam's and GOG's collections for every screen (GameStores / TVStores
// README § Collections: Steam and GOG): one read per store answers every
// collection and the hidden games. Desktop and TV mode read it;
// `followStoreCollections` starts a store's the first time a Library shows
// its Collections row. It reloads quietly (the last answer stays on screen)
// on every settled burst of store activity (`stores-changed`: Steam's files
// changed, GOG's owned list refreshed with its tags), and loudly on Refresh,
// Retry and Check again.
import { api } from '../api';
import {
  colsShown,
  emptyStoreCols,
  storeColsFromAnswer,
  storeCollectionsErrorOf,
  type ColsSource,
  type StoreColsState,
} from '../gamestores/storeCollections';
import { gameStores, onStoresActivity, refreshLibrary } from './gameStores.svelte';

const states = $state<Record<ColsSource, StoreColsState>>({ steam: emptyStoreCols(), gog: emptyStoreCols() });

/** Bumped on every load: a slower, older answer is dropped. */
const gens: Record<ColsSource, number> = { steam: 0, gog: 0 };
/** GOG's Refresh waits for the owned list (and its tags) to reload before reading again. */
const waitingOwned: Record<ColsSource, { seenLoading: boolean; before: number; timer: ReturnType<typeof setTimeout> } | null> = { steam: null, gog: null };
let started = false;

const now = () => Math.floor(Date.now() / 1000);

export const storeCols = {
  state(source: ColsSource): StoreColsState {
    return states[source];
  },
};

/** Reads a store's collections. `quiet`: what is on screen stays while it reads, and a failure keeps it. */
export async function loadStoreCollections(source: ColsSource, opts: { quiet?: boolean } = {}): Promise<void> {
  const gen = ++gens[source];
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
    states[source] = storeColsFromAnswer(answer, now());
    // Hidden in the store since the library last loaded (Steam's file has no
    // event; GOG's tags came with a refresh): the library follows, so every
    // list leaves the game out at once.
    const known = gameStores.hiddenKeys(source);
    if (answer.state === 'ok' && (answer.hidden_keys.length !== known.length || answer.hidden_keys.some((k) => !known.includes(k)))) {
      void refreshLibrary(source);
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

/** Store activity: a waiting Refresh reads once the owned list is back; else a quiet reload. */
function onActivity(source: ColsSource): void {
  const status = gameStores.status(source);
  if (!colsShown(status)) {
    gens[source]++;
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
  const phase = states[source].phase;
  void loadStoreCollections(source, { quiet: phase === 'ok' });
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
    if (phase !== 'idle') {
      gens[source]++;
      states[source] = emptyStoreCols();
    }
    return;
  }
  if (phase === 'idle') void loadStoreCollections(source);
}
