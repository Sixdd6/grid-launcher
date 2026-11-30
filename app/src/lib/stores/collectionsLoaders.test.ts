// The collections loaders keep off the Library's way: each store's list
// loads after the first grid has drawn, a collection's games only while it
// (or the overview) is on screen, and store activity reloads only the list
// and what is on screen. Driven against the store fake (`fakeApi.ts`).
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

const calls = vi.hoisted(() => ({ list: [] as string[], fake: null as null | { handle: (cmd: string, args: Record<string, unknown>) => unknown } }));

vi.mock('../api', async (orig) => {
  const real = (await orig()) as typeof import('../api');
  const ask = (cmd: string, args: Record<string, unknown> = {}) => {
    calls.list.push(cmd);
    return Promise.resolve().then(() => calls.fake!.handle(cmd, args));
  };
  return {
    ...real,
    api: {
      ...real.api,
      itchCollections: () => ask('itch_collections'),
      itchCollectionGames: (collectionId: number, fresh: boolean) => ask('itch_collection_games', { collectionId, fresh }),
      storeCollections: (source: string) => ask('store_collections', { source }),
      storeRefresh: (source: string) => ask('store_refresh', { source }),
    },
  };
});

import { FakeStores } from '../gamestores/fakeApi';
import type { StoreLibrary } from '../api';
import { DEFER_MS } from './collectionsLoad';
import { configureGameStores, gameStores, initGameStores, resetGameStoresForTest } from './gameStores.svelte';
import { ensureItchCollections, itchCols, resetItchColsForTest, setItchColsView } from './itchCollections.svelte';
import { followStoreCollections, resetStoreColsForTest, setStoreColsView, storeCols } from './storeCollections.svelte';
import { colCount } from '../gamestores/itchCollections';

type Handler = (e: { payload: unknown }) => void;

let fake: FakeStores;
let libraryReads = 0;

async function start(): Promise<void> {
  const handlers = new Map<string, Handler>();
  fake = new FakeStores((event, payload) => handlers.get(event)?.({ payload }));
  fake.statuses.itch.itch = { signed_in_with: 'api_key', hidden: { browser: 0, macos_only: 0, not_game: 0 } };
  calls.fake = fake;
  configureGameStores({
    api: {
      storesStatus: async () => fake.handle('stores_status', {}) as never,
      storeLibrary: async (source) => {
        libraryReads++;
        return fake.handle('store_library', { source }) as StoreLibrary;
      },
    },
    listen: (async (event: string, h: Handler) => {
      handlers.set(event, h);
      return () => handlers.delete(event);
    }) as never,
  });
  await initGameStores();
}

/** Lets the fake's answers (promise chains) settle. */
async function settle(): Promise<void> {
  for (let i = 0; i < 20; i++) await Promise.resolve();
}

const count = (cmd: string) => calls.list.filter((c) => c === cmd).length;

beforeEach(async () => {
  vi.useFakeTimers();
  calls.list = [];
  libraryReads = 0;
  await start();
});

afterEach(() => {
  setItchColsView(null);
  resetStoreColsForTest();
  resetItchColsForTest();
  resetGameStoresForTest();
  vi.useRealTimers();
});

describe('itch.io collections', () => {
  it('load the list only, once the first grid has drawn, and no collection’s games', async () => {
    ensureItchCollections();
    ensureItchCollections();
    expect(itchCols.state.phase).toBe('loading');
    await settle();
    expect(count('itch_collections')).toBe(0);
    vi.advanceTimersByTime(DEFER_MS);
    await settle();
    expect(count('itch_collections')).toBe(1);
    expect(count('itch_collection_games')).toBe(0);
    expect(itchCols.state.phase).toBe('ok');
    // The rail counts itch.io's games_count until a collection's games load.
    expect(colCount(itchCols.state, itchCols.state.collections.find((c) => c.id === 5101)!, false)).toEqual({ kind: 'number', n: 6 });
  });

  it('a collection on screen loads its own games; the overview its tiles’ (each once)', async () => {
    ensureItchCollections();
    vi.advanceTimersByTime(DEFER_MS);
    await settle();
    setItchColsView({ kind: 'one', id: 5102 });
    await settle();
    expect(calls.list.filter((c) => c === 'itch_collection_games')).toHaveLength(1);
    expect(itchCols.games(5102)?.phase).toBe('ok');
    expect(itchCols.games(5101)).toBeUndefined();
    setItchColsView({ kind: 'all' });
    await settle();
    expect(count('itch_collection_games')).toBe(2);
    setItchColsView({ kind: 'all' });
    await settle();
    expect(count('itch_collection_games')).toBe(2);
  });

  it('a collections view on screen at start loads the list at once', async () => {
    setItchColsView({ kind: 'one', id: 5101 });
    ensureItchCollections();
    await settle();
    expect(count('itch_collections')).toBe(1);
    expect(count('itch_collection_games')).toBe(1);
  });

  it('store activity reloads the list once per burst and only the games on screen', async () => {
    ensureItchCollections();
    vi.advanceTimersByTime(DEFER_MS);
    await settle();
    setItchColsView({ kind: 'all' });
    await settle();
    setItchColsView({ kind: 'one', id: 5101 });
    calls.list = [];
    fake.changed();
    vi.advanceTimersByTime(200);
    await settle();
    expect(count('itch_collections')).toBe(1);
    expect(calls.list.filter((c) => c === 'itch_collection_games')).toEqual(['itch_collection_games']);
    // Nothing of itch.io on screen: the list only.
    setItchColsView(null);
    calls.list = [];
    fake.changed();
    vi.advanceTimersByTime(200);
    await settle();
    expect(count('itch_collections')).toBe(1);
    expect(count('itch_collection_games')).toBe(0);
    // The overview again: the stale tiles load once more.
    setItchColsView({ kind: 'all' });
    await settle();
    expect(count('itch_collection_games')).toBe(2);
  });
});

describe('Steam and GOG collections', () => {
  it('read once each, after the first grid, and once per burst of activity', async () => {
    followStoreCollections('steam');
    followStoreCollections('steam');
    followStoreCollections('gog');
    expect(storeCols.state('steam').phase).toBe('loading');
    await settle();
    expect(count('store_collections')).toBe(0);
    vi.advanceTimersByTime(DEFER_MS);
    await settle();
    expect(count('store_collections')).toBe(2);
    expect(storeCols.state('steam').phase).toBe('ok');
    calls.list = [];
    fake.changed();
    vi.advanceTimersByTime(200);
    await settle();
    expect(count('store_collections')).toBe(2);
  });

  it('a Collections view on screen reads at once', async () => {
    setStoreColsView('gog', true);
    followStoreCollections('gog');
    await settle();
    expect(count('store_collections')).toBe(1);
  });

  it('a library that keeps disagreeing on hidden games reloads once, not on every read', async () => {
    // The library reads no hidden games; the collections keep naming some.
    const real = fake.handle.bind(fake);
    fake.handle = ((cmd: string, args: Record<string, unknown>) => {
      const answer = real(cmd, args);
      return cmd === 'store_library' ? { ...(answer as StoreLibrary), hidden_keys: [] } : answer;
    }) as typeof fake.handle;
    // One burst of activity before the collections follow: what it reads alone.
    let before = libraryReads;
    fake.changed();
    vi.advanceTimersByTime(200);
    await settle();
    const perBurst = libraryReads - before;
    expect(perBurst).toBeGreaterThan(0);
    expect(gameStores.hiddenKeys('steam')).toEqual([]);
    before = libraryReads;
    followStoreCollections('steam');
    vi.advanceTimersByTime(DEFER_MS);
    await settle();
    expect(storeCols.state('steam').hiddenKeys.length).toBeGreaterThan(0);
    // The disagreement is new: the library reloads once.
    expect(libraryReads - before).toBe(1);
    before = libraryReads;
    for (let i = 0; i < 3; i++) {
      fake.changed();
      vi.advanceTimersByTime(200);
      await settle();
    }
    // Still disagreeing: each burst reads only what it reads anyway.
    expect(libraryReads - before).toBe(3 * perBurst);
  });
});
