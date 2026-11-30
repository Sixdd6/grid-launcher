// itch.io Collections (ItchStore / TVItchStore README § Collections): keys,
// the rail rows, the overview, a collection's view, the switch and the words.
import { describe, expect, it } from 'vitest';
import type { ItchCollectionGame, StoreGame, StoreStatus } from '../api';
import { baseItchStatus, FakeStores } from './fakeApi';
import {
  colCount,
  colGameMatches,
  colTag,
  emptyItchCols,
  findColEntry,
  freeToInstall,
  ITCH_COL_NOT_SHOWN,
  ITCH_COLS_KEY,
  itchBuyCard,
  itchCanSwitchToKey,
  itchColControls,
  itchColCount,
  itchColHiddenChip,
  itchCollectionsErrorOf,
  itchColKey,
  itchColNoMatch,
  itchColPanel,
  itchColRefresh,
  itchColsFallback,
  itchColsRail,
  itchColView,
  itchOverview,
  itchOverviewCount,
  itchOverviewPanel,
  itchOverviewRefresh,
  itchTileLine,
  itchTiles,
  parseItchColKey,
  shownColGames,
  sortCollections,
  unownedCount,
  type ItchColGames,
  type ItchColsState,
} from './itchCollections';

const fake = new FakeStores();
const game = (key: string, over: Partial<StoreGame> = {}): StoreGame => {
  const g = fake.games.find((x) => x.key === key) ?? fake.itchCollectionExtras.find((x) => x.key === key)!;
  return { ...g, ...over };
};
const entry = (key: string, over: Partial<ItchCollectionGame> = {}, g: Partial<StoreGame> = {}): ItchCollectionGame => ({
  game: game(key, g),
  owned: true,
  free: false,
  installable: true,
  store_url: `https://fake-dev.itch.io/${key}`,
  ...over,
});

const installed = entry('itch:48101', {}, { installed: true });
const owned = entry('itch:48107');
const free = entry('itch:48201', { owned: false, free: true });
const paid = entry('itch:48202', { owned: false, installable: false });

const connected = (via: 'api_key' | 'browser' = 'api_key'): StoreStatus => ({
  ...baseItchStatus(),
  connection: 'connected',
  itch: { signed_in_with: via, hidden: { browser: 0, macos_only: 0, not_game: 0 } },
});

const games = (list: ItchCollectionGame[], hidden = 0, phase: ItchColGames['phase'] = 'ok'): ItchColGames => ({
  phase,
  data: { collection_id: 1, games: list, hidden },
  code: '',
  message: '',
});

function loaded(): ItchColsState {
  return {
    ...emptyItchCols(),
    phase: 'ok',
    refreshedAt: 1000,
    collections: [
      { id: 3, title: 'Wishlist', games_count: 1 },
      { id: 1, title: 'Cozy picks', games_count: 7 },
      { id: 2, title: 'play later', games_count: 0 },
      { id: 4, title: 'Sound kits', games_count: 5 },
    ],
    games: {
      1: games([installed, owned, free, paid], 3),
      2: games([]),
      3: games([paid]),
      4: games([], 5),
    },
  };
}

describe('keys', () => {
  it('names the overview and one collection', () => {
    expect(parseItchColKey(ITCH_COLS_KEY)).toEqual({ kind: 'all' });
    expect(itchColKey(5101)).toBe('store:itch:collection:5101');
    expect(parseItchColKey('store:itch:collection:5101')).toEqual({ kind: 'one', id: 5101 });
    expect(parseItchColKey('store:itch:available')).toBeNull();
    expect(parseItchColKey('store:itch:collection:x')).toBeNull();
    expect(parseItchColKey(null)).toBeNull();
  });
});

describe('errors', () => {
  it('reads {code, message}, else other', () => {
    expect(itchCollectionsErrorOf({ code: 'network', message: 'no net' })).toEqual({ code: 'network', message: 'no net' });
    expect(itchCollectionsErrorOf(Object.assign(new Error('x'), { code: 'needs_api_key' }))).toEqual({ code: 'needs_api_key', message: 'x' });
    expect(itchCollectionsErrorOf({ code: 'weird', message: 'm' }).code).toBe('other');
    expect(itchCollectionsErrorOf('boom')).toEqual({ code: 'other', message: 'boom' });
    expect(itchCollectionsErrorOf({ code: 'key_limited', message: 'm' }).code).toBe('key_limited');
  });
});

describe('games and the switch', () => {
  it('shows what can install, and paid games you do not own only with the switch on', () => {
    const all = [installed, owned, free, paid];
    expect(shownColGames(all, false)).toEqual([installed, owned, free]);
    expect(shownColGames(all, true)).toEqual(all);
    expect(unownedCount(all)).toBe(1);
  });

  it('tags NOT OWNED and FREE (free only while not owned, not installed and no job)', () => {
    expect(colTag(paid, paid.game, null)).toBe('NOT OWNED');
    expect(colTag(free, free.game, null)).toBe('FREE');
    expect(colTag(free, { ...free.game, installed: true }, null)).toBeNull();
    expect(colTag(free, free.game, {} as never)).toBeNull();
    expect(colTag(owned, owned.game, null)).toBeNull();
  });

  it('finds an entry by key (the owned one first) and knows a free game to install', () => {
    const st = loaded();
    expect(findColEntry(st, 'itch:48202')?.installable).toBe(false);
    expect(findColEntry(st, 'itch:nope')).toBeNull();
    expect(freeToInstall(free, free.game)).toBe(true);
    expect(freeToInstall(free, { ...free.game, installed: true })).toBe(false);
    expect(freeToInstall(owned, owned.game)).toBe(false);
    expect(freeToInstall(null, null)).toBe(false);
  });

  it('searches by title', () => {
    expect(colGameMatches(free, 'pebble')).toBe(true);
    expect(colGameMatches(free, ' ')).toBe(true);
    expect(colGameMatches(free, 'zzz')).toBe(false);
  });
});

describe('the rail', () => {
  it('has no Collections row unless itch.io is connected', () => {
    expect(itchColsRail(null, loaded(), false, true, 'all')).toBeNull();
    expect(itchColsRail({ ...connected(), connection: 'expired' }, loaded(), false, true, 'all')).toBeNull();
  });

  it('lists the collections alphabetically under it, with counts that follow the switch', () => {
    const r = itchColsRail(connected(), loaded(), false, true, 'all')!;
    expect(r.row).toMatchObject({ label: 'Collections', count: { kind: 'number', n: 4 }, chevron: true, open: true, selected: false, holds: null });
    expect(r.nested.map((n) => n.label)).toEqual(['Cozy picks', 'play later', 'Sound kits', 'Wishlist']);
    expect(r.nested.map((n) => n.count)).toEqual([
      { kind: 'number', n: 3 },
      { kind: 'number', n: 0 },
      { kind: 'number', n: 0 },
      { kind: 'number', n: 0 },
    ]);
    const on = itchColsRail(connected(), loaded(), true, true, 'all')!;
    expect(on.nested.find((n) => n.label === 'Wishlist')?.count).toEqual({ kind: 'number', n: 1 });
  });

  it('folded: the rows stay known (not drawn); holding the open collection it says so', () => {
    const r = itchColsRail(connected(), loaded(), false, false, itchColKey(3))!;
    expect(r.row.open).toBe(false);
    expect(r.nested).toHaveLength(4);
    expect(r.row.holds).toBe('Showing Collections › Wishlist');
    expect(itchColsRail(connected(), loaded(), false, false, ITCH_COLS_KEY)!.row).toMatchObject({ selected: true, holds: null });
  });

  it('loading: a spinner, no chevron, no rows; failed: !; browser sign-in: no count', () => {
    const loading = itchColsRail(connected(), { ...emptyItchCols(), phase: 'loading' }, false, true, 'all')!;
    expect(loading.row).toMatchObject({ count: { kind: 'loading' }, chevron: false });
    expect(loading.nested).toEqual([]);
    const fail = itchColsRail(connected(), { ...emptyItchCols(), phase: 'error' }, false, true, 'all')!;
    expect(fail.row).toMatchObject({ count: { kind: 'attention' }, chevron: false });
    const browser = itchColsRail(connected('browser'), { ...emptyItchCols(), phase: 'needs_api_key' }, false, true, 'all')!;
    expect(browser.row).toMatchObject({ count: null, chevron: false });
    expect(browser.nested).toEqual([]);
  });

  it('reloading over a known list: a spinner, no chevron, the rows stay selectable, and Collections holds the open one', () => {
    const r = itchColsRail(connected(), { ...loaded(), phase: 'loading' }, false, true, itchColKey(1))!;
    expect(r.row).toMatchObject({ count: { kind: 'loading' }, chevron: false, holds: 'Showing Collections › Cozy picks' });
    expect(r.nested.find((n) => n.selected)?.id).toBe(1);
  });

  it('a collection still loading counts with a spinner; one that failed with !; one not asked yet with itch.io\'s count', () => {
    const st = loaded();
    st.games[1] = { phase: 'loading', data: null, code: '', message: '' };
    st.games[2] = { phase: 'error', data: null, code: 'network', message: '' };
    const col = (id: number) => st.collections.find((c) => c.id === id)!;
    expect(colCount(st, col(1), false)).toEqual({ kind: 'loading' });
    expect(colCount(st, col(2), false)).toEqual({ kind: 'attention' });
    delete st.games[4];
    expect(colCount(st, col(4), false)).toEqual({ kind: 'number', n: 5 });
  });

  it('falls back: no itch.io → Installed; a collection that cannot show → the overview', () => {
    const st = loaded();
    expect(itchColsFallback('all', null, st)).toBe('all');
    expect(itchColsFallback(itchColKey(1), { ...connected(), connection: 'not_connected' }, st)).toBe('store:itch:installed');
    expect(itchColsFallback(itchColKey(1), connected(), st)).toBe(itchColKey(1));
    expect(itchColsFallback(itchColKey(99), connected(), st)).toBe(ITCH_COLS_KEY);
    expect(itchColsFallback(itchColKey(1), connected(), { ...st, phase: 'needs_api_key' })).toBe(ITCH_COLS_KEY);
    expect(itchColsFallback(itchColKey(1), connected(), { ...st, phase: 'loading' })).toBe(itchColKey(1));
    expect(itchColsFallback(ITCH_COLS_KEY, connected(), { ...st, phase: 'error' })).toBe(ITCH_COLS_KEY);
  });

  it('sorts without case', () => {
    expect(sortCollections(loaded().collections).map((c) => c.id)).toEqual([1, 2, 4, 3]);
  });
});

describe('the overview', () => {
  it('counts and refreshes per state', () => {
    const now = 1000 + 5 * 60;
    expect(itchOverviewCount(loaded(), now)).toBe('4 collections · updated 5 min ago');
    expect(itchOverviewCount({ ...emptyItchCols(), phase: 'loading' }, now)).toBe('Your collections · loading');
    expect(itchOverviewCount({ ...emptyItchCols(), phase: 'ok', refreshedAt: 1000 }, now)).toBe('No collections · updated 5 min ago');
    expect(itchOverviewCount({ ...emptyItchCols(), phase: 'needs_api_key' }, now)).toBe('Your collections on itch.io');
    expect(itchOverviewCount({ ...emptyItchCols(), phase: 'error' }, now)).toBe('Your collections on itch.io');
    expect(itchOverviewRefresh(loaded())).toBe(true);
    expect(itchOverviewRefresh({ ...emptyItchCols(), phase: 'ok' })).toBe(true);
    expect(itchOverviewRefresh({ ...emptyItchCols(), phase: 'error' })).toBe(false);
    expect(itchOverview({ ...emptyItchCols(), phase: 'idle' })).toBe('loading');
  });

  it('draws tiles: the first four covers, title and the games / don’t own / not shown line', () => {
    const t = itchTiles(loaded(), false);
    expect(t.map((x) => x.title)).toEqual(['Cozy picks', 'play later', 'Sound kits', 'Wishlist']);
    expect(t[0].covers).toHaveLength(4);
    expect(t[0].line).toBe('3 games · 1 you don’t own · 3 not shown');
    expect(t[1].covers).toEqual([]);
    expect(t[1].line).toBe('0 games');
    expect(t[2].line).toBe('0 games · 5 not shown');
    expect(itchTiles(loaded(), true)[0].line).toBe('4 games · 3 not shown');
    expect(itchTileLine(1, 0, 0, false)).toBe('1 game');
  });

  it('a tile still loading or failed says so', () => {
    const st = loaded();
    st.games[1] = { phase: 'loading', data: null, code: '', message: '' };
    st.games[2] = { phase: 'error', data: null, code: 'network', message: '' };
    const t = itchTiles(st, false);
    expect(t[0].line).toBe('Loading…');
    expect(t[1].line).toBe('Couldn’t load');
  });

  it('panels: browser sign-in, no collections (+ Open itch.io on the desktop), can’t load', () => {
    const browser = itchOverviewPanel({ ...emptyItchCols(), phase: 'needs_api_key' }, 'desktop')!;
    expect(browser.title).toBe('Collections need an API key');
    expect(browser.body).toContain('in your browser');
    expect(browser.actions).toEqual([{ label: 'Use an API key', act: 'use_key', primary: true }]);
    expect(itchOverviewPanel({ ...emptyItchCols(), phase: 'needs_api_key' }, 'tv')!.body).toContain('on-screen keyboard');
    const none = itchOverviewPanel({ ...emptyItchCols(), phase: 'ok' }, 'desktop')!;
    expect(none.title).toBe('No collections yet');
    expect(none.actions.map((a) => a.act)).toEqual(['refresh', 'open_itch']);
    expect(itchOverviewPanel({ ...emptyItchCols(), phase: 'ok' }, 'tv')!.actions.map((a) => a.act)).toEqual(['refresh']);
    const fail = itchOverviewPanel({ ...emptyItchCols(), phase: 'error', code: 'network' }, 'desktop')!;
    expect(fail).toMatchObject({ tone: 'err', title: 'Couldn’t load your collections', body: 'GRID couldn’t reach itch.io. Check your connection and try again.' });
    expect(itchOverviewPanel({ ...emptyItchCols(), phase: 'error', code: 'butler_failed', message: 'butler stopped.' }, 'tv')!.body).toBe('butler stopped.');
    expect(itchOverviewPanel(loaded(), 'desktop')).toBeNull();
    expect(itchOverviewPanel({ ...emptyItchCols(), phase: 'loading' }, 'desktop')).toBeNull();
  });
});

describe('a collection', () => {
  const st = loaded();
  const col = (id: number) => st.collections.find((c) => c.id === id)!;
  const any = () => true;

  it('counts with the switch off and on, with the not-shown chip and Refresh', () => {
    const now = 1000 + 5 * 60;
    const off = itchColView(col(1), st.games[1], false, any);
    expect(off.state).toBe('grid');
    expect(itchColCount(off, false, 1000, now)).toBe('3 games you can install · updated 5 min ago');
    const on = itchColView(col(1), st.games[1], true, any);
    expect(itchColCount(on, true, 1000, now)).toBe('4 games · 1 you don’t own · updated 5 min ago');
    expect(itchColHiddenChip(off)).toEqual({ text: '3 not shown', title: ITCH_COL_NOT_SHOWN });
    // Tools show (the itch.io library's hide rules): the tooltip never says they're hidden.
    expect(ITCH_COL_NOT_SHOWN).not.toMatch(/tools?,? (assets|don)/);
    expect(ITCH_COL_NOT_SHOWN).toContain('games and tools it can install');
    expect(itchColRefresh(off)).toBe(true);
    expect(itchColControls(off)).toBe(true);
  });

  it('states: loading, can’t load, empty, only non-games, only games you don’t own, no match', () => {
    const loading = itchColView(col(1), { phase: 'loading', data: null, code: '', message: '' }, false, any);
    expect(loading.state).toBe('loading');
    expect(itchColCount(loading, false, 0, 0)).toBe('Loading…');
    expect(itchColRefresh(loading)).toBe(false);
    expect(itchColHiddenChip(loading)).toBeNull();
    expect(itchColControls(loading)).toBe(false);

    const failG: ItchColGames = { phase: 'error', data: null, code: 'network', message: '' };
    const fail = itchColView(col(1), failG, false, any);
    expect(fail.state).toBe('fail');
    expect(itchColCount(fail, false, 0, 0)).toBe('An itch.io collection');
    expect(itchColPanel(fail, failG, 'desktop')).toMatchObject({ tone: 'err', title: 'Couldn’t load Cozy picks', actions: [{ act: 'retry' }] });

    const empty = itchColView(col(2), st.games[2], false, any);
    expect(empty.state).toBe('empty');
    expect(itchColPanel(empty, st.games[2], 'desktop')).toMatchObject({ title: 'play later is empty', body: 'Add games to it on itch.io. They show here after a refresh.', actions: [{ act: 'refresh', primary: false }] });
    expect(itchColControls(empty)).toBe(false);

    const nongames = itchColView(col(4), st.games[4], false, any);
    expect(nongames.state).toBe('nongames');
    const ng = itchColPanel(nongames, st.games[4], 'desktop')!;
    expect(ng.title).toBe('No games in Sound kits');
    expect(ng.body).toBe('It holds 5 items that aren’t games GRID can install, like assets or books.');
    expect(ng.body).not.toContain('tools');

    const un = itchColView(col(3), st.games[3], false, any);
    expect(un.state).toBe('unowned_only');
    expect(itchColPanel(un, st.games[3], 'desktop')!.body).toBe('Wishlist has 1 game you don’t own. Turn on Show games you don’t own to see it and buy on itch.io.');
    expect(itchColPanel(un, st.games[3], 'tv')!.body).toBe('Wishlist has 1 game you don’t own. Press (LT) to show it and buy on itch.io.');
    expect(itchColView(col(3), st.games[3], true, any).state).toBe('grid');

    const nomatch = itchColView(col(1), st.games[1], false, (g) => colGameMatches(g, 'zzz'));
    expect(nomatch.state).toBe('nomatch');
    expect(itchColPanel(nomatch, st.games[1], 'desktop')).toBeNull();
    expect(itchColNoMatch('Cozy picks', ' fox ')).toBe('No games in Cozy picks match “fox”');
  });
});

describe('cards and the API key', () => {
  it('words the Buy card per mode', () => {
    expect(itchBuyCard('Lumen Drift', 'desktop')).toEqual({ text: 'Opens Lumen Drift on itch.io in your browser' });
    expect(itchBuyCard('Lumen Drift', 'tv')).toEqual({ text: 'Opening Lumen Drift on itch.io in the browser…', sub: 'It opens over TV mode.' });
  });

  it('offers Use an API key only to a connected browser sign-in', () => {
    expect(itchCanSwitchToKey(connected('browser'))).toBe(true);
    expect(itchCanSwitchToKey(connected('api_key'))).toBe(false);
    expect(itchCanSwitchToKey({ ...connected('browser'), connection: 'expired' })).toBe(false);
    expect(itchCanSwitchToKey(null)).toBe(false);
  });
});

describe('a limited API key', () => {
  it('the overview says the key can’t read collections and offers a new key, not Retry', () => {
    const state = { ...emptyItchCols(), phase: 'error' as const, code: 'key_limited' as const, message: 'x' };
    const desk = itchOverviewPanel(state, 'desktop')!;
    expect(desk.title).toBe('This API key can’t read collections');
    expect(desk.tone).toBe('');
    expect(desk.actions.map((a) => a.act)).toEqual(['use_key', 'open_keys']);
    expect(desk.testId).toBe('itch-collections-key-limited');
    const tv = itchOverviewPanel(state, 'tv')!;
    expect(tv.actions.map((a) => a.act)).toEqual(['use_key']);
    expect(tv.body).toContain('on-screen keyboard');
  });
});
