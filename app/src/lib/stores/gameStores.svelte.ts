// The external stores' state for every screen (GameStores and TVStores
// cards): each store's status, its owned library (Installed and Available),
// the last failed sign-in, and the `store-notice` / `store-login` events.
// Fed by `stores_status`, `store_library`, `stores-changed`, `store-login`,
// `store-notice`, `installed-changed` and the downloads snapshots (a store
// row that ends refreshes its store's library). UI-agnostic: the desktop and
// TV mode subscribe to the notices and show them their own way.
//
// Hidden games (Steam's Hidden collection, GOG's hidden games; the library's
// `hidden_keys`) are left out here, in one place: `library`, `installed`,
// `available`, `installedGames` and `updates` never list them, so every
// desktop and TV view (All games, Recent, Updates, a store's Installed and
// Available, search, rail counts) skips them. `game(key)` and `hiddenGames`
// still find them (Details, launch, the Hidden games collection).
//
// The API and the event source are injectable (`configureGameStores`) so the
// tests and the dev-only fake (`gamestores/fakeApi.ts`) drive the same code.
import { listen as tauriListen, type UnlistenFn } from '@tauri-apps/api/event';
import {
  api as realApi,
  STORE_LOGIN_EVENT,
  STORE_NOTICE_EVENT,
  STORES_CHANGED_EVENT,
  type DownloadEntry,
  type StoreGame,
  type StoreLibrary,
  type StoreLoginEvent,
  type StoreNotice,
  type StoreSource,
  type StoreStatus,
} from '../api';
import { ENABLED_STORES } from '../gamestores/marks';
import { storeShown } from '../gamestores/rail';
import { isStoreJob } from '../gamestores/jobs';
import { onSnapshot } from './downloads.svelte';

/** The slice of `api` this store calls. */
export type GameStoresApi = Pick<typeof realApi, 'storesStatus' | 'storeLibrary'>;
export type ListenFn = <T>(event: string, handler: (e: { payload: T }) => void) => Promise<UnlistenFn>;

let deps: { api: GameStoresApi; listen: ListenFn } = { api: realApi, listen: tauriListen as ListenFn };

/** Swaps the API and event source (tests, the dev-only fake). Call before `initGameStores`. */
export function configureGameStores(next: Partial<{ api: GameStoresApi; listen: ListenFn }>): void {
  deps = { ...deps, ...next };
}

type State = {
  statuses: StoreStatus[];
  libraries: Partial<Record<StoreSource, StoreLibrary>>;
  /** The last failed sign-in's error per store (shown on its Settings card). */
  loginErrors: Partial<Record<StoreSource, string>>;
  /** Its machine-readable reason, when the backend sent one (itch.io's `code`). */
  loginCodes: Partial<Record<StoreSource, string>>;
  /** The stores whose sign-in page is open in the system browser (itch.io's `waiting_for_browser`). */
  waiting: StoreSource[];
  loaded: boolean;
};

const state = $state<State>({ statuses: [], libraries: {}, loginErrors: {}, loginCodes: {}, waiting: [], loaded: false });

// ── Pure helpers (exported for tests) ──────────────────────────────────

/** Only the stores this build shows. */
export function enabledStatuses(list: readonly StoreStatus[]): StoreStatus[] {
  return list.filter((s) => (ENABLED_STORES as readonly string[]).includes(s.source));
}

/**
 * itch.io's `waiting_for_browser` as the connection it sits on: every screen
 * but the itch.io card reads only connected / expired / not connected, so a
 * browser sign-in shows as the store's state before it (expired when the
 * status still names the account, else not connected), and the waiting
 * stores are listed apart.
 */
export function settleBrowserWaits(list: readonly StoreStatus[]): { statuses: StoreStatus[]; waiting: StoreSource[] } {
  const waiting: StoreSource[] = [];
  const statuses = list.map((s) => {
    if (s.connection !== 'waiting_for_browser') return s;
    waiting.push(s.source);
    return { ...s, connection: s.username.trim() !== '' ? ('expired' as const) : ('not_connected' as const) };
  });
  return { statuses, waiting };
}

/** A library without the games hidden in the store (`hidden_keys`; absent reads as none). */
export function visibleLibrary(lib: StoreLibrary): StoreLibrary {
  const hidden = lib.hidden_keys ?? [];
  if (hidden.length === 0) return lib;
  const out = new Set(hidden);
  return {
    ...lib,
    installed: lib.installed.filter((g) => !out.has(g.key)),
    available: lib.available.filter((g) => !out.has(g.key)),
  };
}

type Memo<T> = { installed: unknown; available: unknown; hidden: unknown; value: T };

/**
 * `make(lib)`, remembered per library while its games and hidden keys stay
 * the same arrays (a library is replaced, never changed in place): reading it
 * again gives the same value, so what derives from it doesn't redraw, and the
 * work runs once per library rather than once per read.
 */
export function memoPerLibrary<T>(make: (lib: StoreLibrary) => T): (lib: StoreLibrary) => T {
  const memo = new WeakMap<object, Memo<T>>();
  return (lib) => {
    const { installed, available, hidden_keys: hidden } = lib;
    const hit = memo.get(lib);
    if (hit && hit.installed === installed && hit.available === available && hit.hidden === hidden) return hit.value;
    const value = make(lib);
    memo.set(lib, { installed, available, hidden, value });
    return value;
  };
}

const visibleOf = memoPerLibrary(visibleLibrary);
const hiddenSetOf = memoPerLibrary((lib) => new Set(lib.hidden_keys ?? []));
/** Every game of a library by key, installed first. */
const gamesByKeyOf = memoPerLibrary((lib) => {
  const out = new Map<string, StoreGame>();
  for (const g of [...lib.installed, ...lib.available]) if (!out.has(g.key)) out.set(g.key, g);
  return out;
});

/** The games of a library that are hidden in the store, installed first. */
export function hiddenGamesOf(lib: StoreLibrary | null | undefined): StoreGame[] {
  if (!lib) return [];
  const hidden = new Set(lib.hidden_keys ?? []);
  return [...lib.installed, ...lib.available].filter((g) => hidden.has(g.key));
}

/** The game with `key` in any loaded library, installed first (hidden games too). */
export function findStoreGame(libraries: Partial<Record<StoreSource, StoreLibrary>>, key: string): StoreGame | null {
  for (const lib of Object.values(libraries)) {
    if (!lib) continue;
    const hit = lib.installed.find((g) => g.key === key) ?? lib.available.find((g) => g.key === key);
    if (hit) return hit;
  }
  return null;
}

/** The store rows that reached a terminal status since `prev` (they change what is installed). */
export function endedStoreRows(prev: ReadonlyMap<number, string>, entries: readonly DownloadEntry[]): DownloadEntry[] {
  const terminal = new Set(['completed', 'failed', 'cancelled']);
  return entries.filter((e) => isStoreJob(e) && terminal.has(e.status) && prev.has(e.id) && !terminal.has(prev.get(e.id) ?? ''));
}

// ── Reads ──────────────────────────────────────────────────────────────

export const gameStores = {
  get loaded(): boolean {
    return state.loaded;
  },
  /** Every enabled store's status, in the backend's order. */
  get statuses(): StoreStatus[] {
    return state.statuses;
  },
  status(source: StoreSource): StoreStatus | null {
    return state.statuses.find((s) => s.source === source) ?? null;
  },
  /** The store's library without its hidden games (`hidden_keys` keeps their keys). */
  library(source: StoreSource): StoreLibrary | null {
    const lib = state.libraries[source];
    return lib ? visibleOf(lib) : null;
  },
  installed(source: StoreSource): StoreGame[] {
    return this.library(source)?.installed ?? [];
  },
  available(source: StoreSource): StoreGame[] {
    return this.library(source)?.available ?? [];
  },
  /** Any game by key, hidden ones too (Details, launch, a collection's games). */
  game(key: string): StoreGame | null {
    // `findStoreGame`, by each library's key map (a collection asks for every game it holds).
    for (const lib of Object.values(state.libraries)) {
      const hit = lib ? gamesByKeyOf(lib).get(key) : undefined;
      if (hit) return hit;
    }
    return null;
  },
  /** The keys of the games hidden in the store (Steam, GOG; none for the others). */
  hiddenKeys(source: StoreSource): string[] {
    return state.libraries[source]?.hidden_keys ?? [];
  },
  /** Whether the game with `key` is hidden in its store. */
  isHidden(key: string): boolean {
    return Object.values(state.libraries).some((lib) => lib !== undefined && hiddenSetOf(lib).has(key));
  },
  /** The store's hidden games, installed first (the Hidden games collection shows them). */
  hiddenGames(source: StoreSource): StoreGame[] {
    return hiddenGamesOf(state.libraries[source]);
  },
  /** Every installed game of every store that has a rail group (All games, Recent, Updates mix them in); never a hidden one. */
  get installedGames(): StoreGame[] {
    return state.statuses.filter(storeShown).flatMap((s) => this.installed(s.source));
  },
  /** Installed store games with an update (Library › Updates counts them). */
  get updates(): StoreGame[] {
    return this.installedGames.filter((g) => g.update_version !== '');
  },
  loginError(source: StoreSource): string {
    return state.loginErrors[source] ?? '';
  },
  /** The last failed sign-in's code (itch.io: `port_busy`, `denied`, …), `''` when none was sent. */
  loginCode(source: StoreSource): string {
    return state.loginCodes[source] ?? '';
  },
  /** Whether the store's sign-in page is open in the system browser (itch.io). */
  waitingForBrowser(source: StoreSource): boolean {
    return state.waiting.includes(source);
  },
};

// ── Writes ─────────────────────────────────────────────────────────────

/** Re-reads one store's library. A failure leaves the last one on screen. */
export async function refreshLibrary(source: StoreSource): Promise<void> {
  try {
    const lib = await deps.api.storeLibrary(source);
    state.libraries = { ...state.libraries, [source]: lib };
    // The library carries the freshest status too (the other stores' waits stay as they were).
    const others = state.waiting.filter((w) => w !== source);
    applyStatuses(state.statuses.map((s) => (s.source === source ? lib.status : s)));
    state.waiting = [...others, ...state.waiting.filter((w) => w === source)];
  } catch {
    // Kept: the store's last library stays.
  }
}

function applyStatuses(list: readonly StoreStatus[]): void {
  const settled = settleBrowserWaits(enabledStatuses(list));
  state.statuses = settled.statuses;
  state.waiting = settled.waiting;
}

/** Re-reads every status, then the libraries of the stores with a rail group. */
export async function refreshGameStores(): Promise<void> {
  try {
    applyStatuses(await deps.api.storesStatus());
  } catch {
    // No stores readable (an older backend): no store groups.
  }
  state.loaded = true;
  await Promise.all(state.statuses.filter(storeShown).map((s) => refreshLibrary(s.source)));
}

/** Records a sign-in that failed before any `store-login` (itch.io's port 41275 busy), with its code. */
export function setLoginError(source: StoreSource, error: string, code = ''): void {
  state.loginErrors = { ...state.loginErrors, [source]: error };
  state.loginCodes = { ...state.loginCodes, [source]: code };
}

/** Clears the failed sign-in line (a new attempt starts). */
export function clearLoginError(source: StoreSource): void {
  if (!(source in state.loginErrors) && !(source in state.loginCodes)) return;
  const { [source]: _gone, ...rest } = state.loginErrors;
  const { [source]: _code, ...codes } = state.loginCodes;
  state.loginErrors = rest;
  state.loginCodes = codes;
}

const noticeListeners = new Set<(n: StoreNotice) => void>();
const loginListeners = new Set<(e: StoreLoginEvent, wasExpired: boolean) => void>();

/** Every `store-notice` from now on (the desktop's cards, TV mode's cards). */
export function onStoreNotice(fn: (n: StoreNotice) => void): () => void {
  noticeListeners.add(fn);
  return () => noticeListeners.delete(fn);
}

/** Every finished sign-in (`store-login`), with whether the login had expired before. */
export function onStoreLogin(fn: (e: StoreLoginEvent, wasExpired: boolean) => void): () => void {
  loginListeners.add(fn);
  return () => loginListeners.delete(fn);
}

const activityListeners = new Set<() => void>();

/**
 * Every settled burst of store activity (a `stores-changed`, an install that
 * ended, `installed-changed`), after the libraries were asked again. itch.io's
 * collections reload on it.
 */
export function onStoresActivity(fn: () => void): () => void {
  activityListeners.add(fn);
  return () => activityListeners.delete(fn);
}

let started: Promise<() => void> | null = null;
let refreshTimer: ReturnType<typeof setTimeout> | null = null;

/** Refreshes the libraries once a burst of events settles. */
function scheduleLibraries(): void {
  if (refreshTimer !== null) clearTimeout(refreshTimer);
  refreshTimer = setTimeout(() => {
    refreshTimer = null;
    void Promise.all(state.statuses.filter(storeShown).map((s) => refreshLibrary(s.source)));
    for (const fn of activityListeners) fn();
  }, 150);
}

/**
 * Starts the store once for the app's life (either shell may call it; the
 * second call shares the first). Answers the function that stops it.
 */
export function initGameStores(): Promise<() => void> {
  if (started) return started;
  started = (async () => {
    const offs: UnlistenFn[] = [];
    offs.push(
      await deps.listen<StoreStatus[]>(STORES_CHANGED_EVENT, (e) => {
        applyStatuses(e.payload);
        state.loaded = true;
        scheduleLibraries();
      }),
    );
    offs.push(
      await deps.listen<StoreLoginEvent>(STORE_LOGIN_EVENT, (e) => {
        const ev = e.payload;
        const wasExpired = state.statuses.find((s) => s.source === ev.source)?.connection === 'expired';
        // A pasted itch.io key's failure is the key form's to say (`via: 'api_key'`), not the card's.
        if (ev.outcome === 'failed' && ev.via !== 'api_key') setLoginError(ev.source, ev.error, ev.code ?? '');
        else if (ev.outcome === 'connected') clearLoginError(ev.source);
        for (const fn of loginListeners) fn(ev, wasExpired);
        if (ev.outcome === 'connected') void refreshGameStores();
      }),
    );
    offs.push(
      await deps.listen<StoreNotice>(STORE_NOTICE_EVENT, (e) => {
        for (const fn of noticeListeners) fn(e.payload);
      }),
    );
    offs.push(await deps.listen<unknown>('installed-changed', () => scheduleLibraries()));
    let book = new Map<number, string>();
    const offSnap = onSnapshot((entries) => {
      if (endedStoreRows(book, entries).length > 0) scheduleLibraries();
      book = new Map(entries.map((e) => [e.id, e.status]));
    });
    await refreshGameStores();
    return () => {
      for (const off of offs) off();
      offSnap();
      if (refreshTimer !== null) clearTimeout(refreshTimer);
      started = null;
    };
  })();
  return started;
}

/** Test-only: forget everything. */
export function resetGameStoresForTest(): void {
  state.statuses = [];
  state.libraries = {};
  state.loginErrors = {};
  state.loginCodes = {};
  state.waiting = [];
  state.loaded = false;
  started = null;
  noticeListeners.clear();
  loginListeners.clear();
  activityListeners.clear();
}
