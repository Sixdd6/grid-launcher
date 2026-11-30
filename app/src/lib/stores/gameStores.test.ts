import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import {
  configureGameStores,
  endedStoreRows,
  enabledStatuses,
  findStoreGame,
  gameStores,
  hiddenGamesOf,
  initGameStores,
  onStoreLogin,
  onStoreNotice,
  resetGameStoresForTest,
  visibleLibrary,
} from './gameStores.svelte';
import { FakeStores } from '../gamestores/fakeApi';
import { row, status } from '../gamestores/fixtures.test-util';
import type { StoreCollections, StoreLibrary } from '../api';

type Handler = (e: { payload: unknown }) => void;

function harness() {
  const handlers = new Map<string, Handler>();
  const fake = new FakeStores((event, payload) => handlers.get(event)?.({ payload }));
  configureGameStores({
    api: {
      storesStatus: async () => fake.handle('stores_status', {}) as never,
      storeLibrary: async (source) => fake.handle('store_library', { source }) as StoreLibrary,
    },
    listen: (async (event: string, h: Handler) => {
      handlers.set(event, h);
      return () => handlers.delete(event);
    }) as never,
  });
  return { fake, handlers };
}

afterEach(() => {
  resetGameStoresForTest();
  vi.useRealTimers();
});

describe('pure helpers', () => {
  it('keeps enabled stores only', () => {
    expect(enabledStatuses([status(), status({ source: 'epic' }), status({ source: 'amazon' }), status({ source: 'steam' })]).map((s) => s.source)).toEqual(['gog', 'epic', 'amazon', 'steam']);
  });
  it('finds a game in any library', () => {
    const fake = new FakeStores();
    const lib = fake.library();
    expect(findStoreGame({ gog: lib }, 'gog:1001')?.title).toBe('Ashen Tide');
    expect(findStoreGame({ gog: lib }, 'gog:404')).toBeNull();
  });
  it('leaves hidden games out of a library, and finds them apart', () => {
    const lib = new FakeStores().library('gog');
    expect(lib.hidden_keys).toEqual(['gog:1008']);
    const shown = visibleLibrary(lib);
    expect(shown.available.map((g) => g.key)).not.toContain('gog:1008');
    expect(shown.available).toHaveLength(lib.available.length - 1);
    expect(shown.hidden_keys).toEqual(['gog:1008']);
    expect(hiddenGamesOf(lib).map((g) => g.title)).toEqual(['Quarry Nine']);
    // An older backend sends no `hidden_keys`: nothing is hidden.
    const old = { ...lib, hidden_keys: undefined } as unknown as StoreLibrary;
    expect(visibleLibrary(old)).toBe(old);
    expect(hiddenGamesOf(old)).toEqual([]);
  });
  it('sees store rows that ended', () => {
    const prev = new Map([[1, 'downloading']]);
    expect(endedStoreRows(prev, [row({ id: 1, status: 'completed' })])).toHaveLength(1);
    expect(endedStoreRows(prev, [row({ id: 1, status: 'installing' })])).toHaveLength(0);
    expect(endedStoreRows(new Map(), [row({ id: 1, status: 'completed' })])).toHaveLength(0);
  });
});

describe('the store', () => {
  it('loads statuses and libraries on start', async () => {
    harness();
    await initGameStores();
    expect(gameStores.loaded).toBe(true);
    expect(gameStores.status('gog')?.connection).toBe('connected');
    expect(gameStores.installed('gog').map((g) => g.title)).toEqual(['Ashen Tide', 'Lanternfall', 'Brightwater']);
    // Quarry Nine is hidden on GOG: no list shows it, but it is still found by key.
    expect(gameStores.available('gog')).toHaveLength(4);
    expect(gameStores.library('gog')?.available).toHaveLength(4);
    expect(gameStores.hiddenKeys('gog')).toEqual(['gog:1008']);
    expect(gameStores.isHidden('gog:1008')).toBe(true);
    expect(gameStores.isHidden('gog:1007')).toBe(false);
    expect(gameStores.hiddenGames('gog').map((g) => g.title)).toEqual(['Quarry Nine']);
    expect(gameStores.game('gog:1008')?.title).toBe('Quarry Nine');
    expect(gameStores.game('gog:1006')?.title).toBe('Marrowind Keep');
    expect(gameStores.updates.map((g) => g.title)).toEqual(['Lanternfall', 'Kiln & Kettle']);
  });

  it('follows stores-changed and refreshes the libraries', async () => {
    vi.useFakeTimers();
    const { fake } = harness();
    await initGameStores();
    fake.scenario('expired');
    expect(gameStores.status('gog')?.connection).toBe('expired');
    await vi.advanceTimersByTimeAsync(200);
    expect(gameStores.available('gog')).toEqual([]);
  });

  it('keeps a failed sign-in’s error and clears it on success', async () => {
    const { handlers } = harness();
    await initGameStores();
    const seen: string[] = [];
    onStoreLogin((e, wasExpired) => seen.push(`${e.outcome}:${wasExpired}`));
    handlers.get('store-login')!({ payload: { source: 'gog', outcome: 'failed', username: '', error: 'GOG returned an error.' } });
    expect(gameStores.loginError('gog')).toBe('GOG returned an error.');
    handlers.get('store-login')!({ payload: { source: 'gog', outcome: 'connected', username: 'sam_plays', error: '' } });
    expect(gameStores.loginError('gog')).toBe('');
    expect(seen).toEqual(['failed:false', 'connected:false']);
  });

  it('keeps an itch.io sign-in’s code, and leaves a pasted key’s failure to the key form', async () => {
    const { handlers } = harness();
    await initGameStores();
    const seen: string[] = [];
    onStoreLogin((e) => seen.push(`${e.outcome}:${e.via}`));
    const login = handlers.get('store-login')!;
    login({ payload: { source: 'itch', outcome: 'failed', username: '', error: 'You cancelled the itch.io sign-in.', code: 'denied', via: 'browser' } });
    expect(gameStores.loginError('itch')).toBe('You cancelled the itch.io sign-in.');
    expect(gameStores.loginCode('itch')).toBe('denied');
    login({ payload: { source: 'itch', outcome: 'connected', username: 'sam-plays', error: '', code: '', via: 'browser' } });
    expect(gameStores.loginCode('itch')).toBe('');
    login({ payload: { source: 'itch', outcome: 'failed', username: '', error: 'invalid key', code: 'key_rejected', via: 'api_key' } });
    expect(gameStores.loginError('itch')).toBe('');
    expect(gameStores.loginCode('itch')).toBe('');
    // Listeners still hear it, with its `via`.
    expect(seen).toEqual(['failed:browser', 'connected:browser', 'failed:api_key']);
  });

  it('hands store notices to subscribers', async () => {
    const { handlers } = harness();
    await initGameStores();
    const got: string[] = [];
    onStoreNotice((n) => got.push(n.message));
    handlers.get('store-notice')!({ payload: { source: 'gog', message: 'gogdl installed', detail: '', error: false, action: null } });
    expect(got).toEqual(['gogdl installed']);
  });
});

describe('the fake', () => {
  it('queues an install and finishes it on tick', () => {
    const events: string[] = [];
    const fake = new FakeStores((e) => events.push(e));
    fake.handle('store_install', { request: { key: 'gog:1007', platform: 'linux', language: 'English', dlc_ids: [], install_dir: '', compat_tool: '' } });
    expect(fake.entries[0]).toMatchObject({ kind: 'store_install', status: 'downloading', source_id: 'gog:1007' });
    for (let i = 0; i < 200 && fake.entries[0].status !== 'completed'; i++) fake.tick();
    expect(fake.entries[0].status).toBe('completed');
    expect(fake.games.find((g) => g.key === 'gog:1007')?.installed).toBe(true);
    expect(events).toContain('store-notice');
  });
  it('applies scenarios and restores the base data', () => {
    const fake = new FakeStores();
    fake.scenario('emptyInstalled');
    expect(fake.library().installed).toEqual([]);
    fake.scenario('normal');
    expect(fake.library().installed).toHaveLength(3);
  });
  it('answers store_collections for Steam and GOG', () => {
    const fake = new FakeStores();
    const steam = fake.handle('store_collections', { source: 'steam' }) as StoreCollections;
    expect(steam.state).toBe('ok');
    expect(steam.collections.map((c) => [c.name, c.kind])).toEqual([
      ['Favorites', 'favorites'],
      ['Couch co-op', 'handmade'],
      ['Emulators', 'handmade'],
      ['Installed', 'dynamic'],
      ['Weekend list', 'handmade'],
      ['Hidden games', 'hidden'],
    ]);
    // The hidden game leaves the handmade collection (counted as not shown); Hidden games has it.
    expect(steam.collections[1].game_keys).toEqual(['steam:9100002', 'steam:9100005']);
    expect(steam.collections[1].not_shown).toBe(1);
    expect(steam.collections[2].not_shown).toBe(24);
    expect(steam.collections[5].game_keys).toEqual(['steam:9100007']);
    expect(steam.hidden_keys).toEqual(fake.library('steam').hidden_keys);
    const gog = fake.handle('store_collections', { source: 'gog' }) as StoreCollections;
    expect(gog.collections.map((c) => [c.name, c.kind])).toEqual([
      ['backlog', 'tag'],
      ['Co-op', 'tag'],
      ['Finished', 'tag'],
      ['Hidden games', 'hidden'],
    ]);
    expect(gog.collections[0].game_keys).toEqual(['gog:1004', 'gog:1005', 'gog:1007']);
    expect(gog.collections[0].not_shown).toBe(1);
    fake.steamUserdataMissing = true;
    expect((fake.handle('store_collections', { source: 'steam' }) as StoreCollections).state).toBe('not_found');
    fake.collectionsFailure.gog = 'network';
    expect(() => fake.handle('store_collections', { source: 'gog' })).toThrow(/reach GOG/);
    expect(() => fake.handle('store_collections', { source: 'epic' })).toThrow(/Steam and GOG only/);
    fake.statuses.steam.connection = 'not_connected';
    expect(fake.handle('store_collections', { source: 'steam' })).toEqual({ state: 'not_connected', collections: [], hidden_keys: [] });
  });
  it('answers NOT_HANDLED for other commands', async () => {
    const { NOT_HANDLED } = await import('../gamestores/fakeApi');
    expect(new FakeStores().handle('list_installed', {})).toBe(NOT_HANDLED);
  });
});
