// When the collections of itch.io, Steam, GOG and RomM load, kept off the
// Library's way: each store's list loads once the Library's first grid has
// drawn (`deferLoad`), a collection's games only when it or its store's
// Collections overview is on screen (`colsOnScreen`, `itchIdsToLoad`), a few
// at a time (`runLimited`), and an answer the same as the last one leaves the
// state alone (`sameAnswer`), so nothing the grids derive from changes under
// the pointer. Pure, but for the timers.
import { parseItchColKey, type ItchColGames } from '../gamestores/itchCollections';
import { parseStoreColKey, type ColsSource } from '../gamestores/storeCollections';
import { parseRommColKey } from '../romm/collections';

// ── Deferring the first load ─────────────────────────────────────────────

/** How long a deferred load waits before it asks for an idle moment (ms). */
export const DEFER_MS = 600;
/** The longest the idle moment may take to come (ms). */
export const IDLE_TIMEOUT_MS = 1500;

export type DeferredLoad = {
  /** Runs it now if it hasn't run (a view of it opened). */
  flush(): void;
  /** Drops it (a disconnect, a reset). */
  cancel(): void;
  readonly pending: boolean;
};

type IdleWindow = {
  requestIdleCallback?: (fn: () => void, opts?: { timeout: number }) => number;
  cancelIdleCallback?: (id: number) => void;
};

/**
 * Runs `fn` once the app is idle: after `DEFER_MS`, then at the next idle
 * moment (at most `IDLE_TIMEOUT_MS` later; at once where the browser has no
 * idle callback). `flush` runs it at once, `cancel` never.
 */
export function deferLoad(fn: () => void): DeferredLoad {
  let done = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let idle: number | null = null;
  const w = (typeof window === 'undefined' ? {} : window) as IdleWindow;
  const clear = () => {
    if (timer !== null) clearTimeout(timer);
    if (idle !== null) w.cancelIdleCallback?.(idle);
    timer = null;
    idle = null;
  };
  const run = () => {
    if (done) return;
    done = true;
    clear();
    fn();
  };
  timer = setTimeout(() => {
    timer = null;
    if (typeof w.requestIdleCallback === 'function') idle = w.requestIdleCallback(run, { timeout: IDLE_TIMEOUT_MS });
    else run();
  }, DEFER_MS);
  return {
    flush: run,
    cancel() {
      done = true;
      clear();
    },
    get pending() {
      return !done;
    },
  };
}

// ── A few at a time ──────────────────────────────────────────────────────

/** How many collections' games load at once (the overview's tiles). */
export const GAMES_AT_ONCE = 2;

/** Runs `fn` over `items`, at most `limit` at once; settles when all have (a failure doesn't stop the rest). */
export async function runLimited<T>(items: readonly T[], limit: number, fn: (item: T) => Promise<unknown>): Promise<void> {
  let next = 0;
  const worker = async () => {
    while (next < items.length) {
      const item = items[next++];
      try {
        await fn(item);
      } catch {
        // Each load keeps its own error state.
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(Math.max(1, limit), items.length) }, worker));
}

// ── What is on screen ────────────────────────────────────────────────────

/** The collections view a Library shows: a store's overview or one collection, or none. */
export type ColsOnScreen =
  | { store: 'itch'; kind: 'all' }
  | { store: 'itch'; kind: 'one'; id: number }
  | { store: ColsSource; kind: 'all' | 'one' }
  | { store: 'romm'; kind: 'all' }
  | { store: 'romm'; kind: 'one'; id: string }
  | null;

/** The collections view a rail key names, or `null` for any other row. */
export function colsOnScreen(key: string | null | undefined): ColsOnScreen {
  const itch = parseItchColKey(key);
  if (itch) return itch.kind === 'all' ? { store: 'itch', kind: 'all' } : { store: 'itch', kind: 'one', id: itch.id };
  const sc = parseStoreColKey(key);
  if (sc) return { store: sc.source, kind: sc.kind };
  const romm = parseRommColKey(key);
  if (romm) return romm.kind === 'all' ? { store: 'romm', kind: 'all' } : { store: 'romm', kind: 'one', id: romm.id };
  return null;
}

/**
 * The itch.io collections whose games to load for what is on screen: the
 * open one, or every tile of the overview (an open one that isn't in the
 * list shows the overview). Only those not asked yet, or `stale` (loaded
 * before the list last reloaded). None while nothing of itch.io shows.
 */
export function itchIdsToLoad(
  view: { kind: 'all' } | { kind: 'one'; id: number } | null,
  ids: readonly number[],
  games: Readonly<Record<number, ItchColGames | undefined>>,
  stale: ReadonlySet<number>,
): number[] {
  if (view === null) return [];
  const want = view.kind === 'one' && ids.includes(view.id) ? [view.id] : [...ids];
  return want.filter((id) => games[id] === undefined || stale.has(id));
}

// ── Answers ──────────────────────────────────────────────────────────────

/** Two answers carry the same data (a quiet reload that changed nothing leaves the state alone). */
export function sameAnswer(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  try {
    return JSON.stringify(a) === JSON.stringify(b);
  } catch {
    return false;
  }
}

/** A hidden-games list as one comparable value (order-free). */
export function hiddenSignature(keys: readonly string[]): string {
  return [...new Set(keys)].sort().join('\n');
}

/**
 * Whether the store's collections read named other hidden games than the
 * library has, so the library should reload. Only once per disagreement:
 * `lastAsked` is the hidden list that last asked for a reload, and the same
 * list doesn't ask again (a store whose two reads keep disagreeing would
 * otherwise reload its library on every read). `next` is what to remember.
 */
export function hiddenReloadNeeded(
  answer: readonly string[],
  known: readonly string[],
  lastAsked: string | null,
): { reload: boolean; next: string | null } {
  const sig = hiddenSignature(answer);
  if (sig === hiddenSignature(known)) return { reload: false, next: null };
  if (sig === lastAsked) return { reload: false, next: lastAsked };
  return { reload: true, next: sig };
}
