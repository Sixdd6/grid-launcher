// Steam and GOG Collections (GameStores / TVStores README § Collections:
// Steam and GOG): keys, the rail, the overview, a collection, Hidden games.
import { describe, expect, it } from 'vitest';
import type { StoreCollection, StoreCollections, StoreGame, StoreStatus } from '../api';
import { FakeStores } from './fakeApi';
import {
  colChips,
  colCount,
  colDescription,
  colLine,
  colMatchCount,
  colNoMatch,
  colPanel,
  colSearchable,
  colsNoneHidLine,
  colsOverviewCount,
  colsOverviewPanel,
  colsOverviewRefresh,
  colsShown,
  colsTiles,
  colTitle,
  emptyStoreCols,
  findStoreCollection,
  hiddenChip,
  hiddenDetailsLine,
  openLibraryCard,
  parseStoreColKey,
  storeColKey,
  storeCollectionsErrorOf,
  storeColsFallback,
  storeColsFold,
  storeColsFromAnswer,
  storeColsKey,
  storeColsOverview,
  storeColsRail,
  storeColView,
  storeHiddenKey,
  type StoreColsState,
} from './storeCollections';

const fake = new FakeStores();
const status = (source: 'steam' | 'gog', over: Partial<StoreStatus> = {}): StoreStatus => ({ ...fake.statuses[source], ...over });
const answer = (source: 'steam' | 'gog') => fake.handle('store_collections', { source }) as StoreCollections;
const okState = (source: 'steam' | 'gog'): StoreColsState => storeColsFromAnswer(answer(source), 1000);
const gameOf = (key: string): StoreGame | null => fake.games.find((g) => g.key === key) ?? null;
const col = (over: Partial<StoreCollection>): StoreCollection => ({ id: 'uc-x', name: 'Cozy evenings', kind: 'handmade', game_keys: [], not_shown: 0, ...over });

describe('keys', () => {
  it('round-trips the overview, a collection with an opaque id and Hidden games', () => {
    expect(parseStoreColKey(storeColsKey('steam'))).toEqual({ source: 'steam', kind: 'all' });
    expect(parseStoreColKey(storeColKey('gog', 'a b:c'))).toEqual({ source: 'gog', kind: 'one', id: 'a b:c' });
    expect(parseStoreColKey(storeHiddenKey('steam'))).toEqual({ source: 'steam', kind: 'one', id: 'hidden' });
    expect(parseStoreColKey('store:steam:installed')).toBeNull();
    expect(parseStoreColKey('store:itch:collections')).toBeNull();
    expect(parseStoreColKey(null)).toBeNull();
    expect(storeColsFold('steam')).toBe('steam:collections');
    expect(storeColsFold('gog')).toBe('gog:collections');
  });
  it('reads a refusal as {code, message}', () => {
    expect(storeCollectionsErrorOf({ code: 'network', message: 'x' })).toEqual({ code: 'network', message: 'x' });
    expect(storeCollectionsErrorOf({ code: 'weird' })).toEqual({ code: 'unreadable', message: '' });
    expect(storeCollectionsErrorOf('boom')).toEqual({ code: 'unreadable', message: 'boom' });
  });
});

describe('the rail', () => {
  it('shows only while the store can list your games', () => {
    expect(colsShown(status('steam'))).toBe(true);
    expect(colsShown(status('steam', { connection: 'expired' }))).toBe(false);
    expect(colsShown(status('steam', { steam: { ...fake.statuses.steam.steam!, key: 'none' } }))).toBe(false);
    expect(colsShown(null)).toBe(false);
  });
  it('counts collections, then Favorites, A-Z with marks, a hairline and Hidden games', () => {
    const rail = storeColsRail('steam', status('steam'), okState('steam'), true, 'store:steam:installed', gameOf)!;
    expect(rail.row.count).toEqual({ kind: 'number', n: 5 });
    expect(rail.row.chevron).toBe(true);
    expect(rail.nested.map((n) => n.label)).toEqual(['Favorites', 'Couch co-op', 'Emulators', 'Installed', 'Weekend list', 'Hidden games']);
    expect(rail.nested[0].marks).toEqual({ star: true, smart: false, hidden: false });
    expect(rail.nested[3].marks.smart).toBe(true);
    expect(rail.nested[5]).toMatchObject({ separator: true, marks: { hidden: true }, count: { kind: 'number', n: 1 } });
    expect(rail.nested[1].count).toEqual({ kind: 'number', n: 2 });
    expect(rail.row.testId).toBe('library-rail-steam-collections');
    expect(rail.nested[1].testId).toBe('library-rail-steam-collection-uc-7f3a9c');
  });
  it('holds a collection while folded, spins while reading, warns when it can’t read', () => {
    const st = okState('gog');
    const key = storeColKey('gog', '5001');
    const folded = storeColsRail('gog', status('gog'), st, false, key, gameOf)!;
    expect(folded.row.holds).toBe('Showing Collections › backlog');
    expect(folded.row.heldName).toBe('backlog');
    expect(storeColsRail('gog', status('gog'), st, true, key, gameOf)!.row.holds).toBeNull();
    const loading = storeColsRail('gog', status('gog'), { ...emptyStoreCols(), phase: 'loading' }, true, '', gameOf)!;
    expect(loading.row.count).toEqual({ kind: 'loading' });
    expect(loading.row.chevron).toBe(false);
    expect(loading.nested).toEqual([]);
    const failed = storeColsRail('gog', status('gog'), { ...emptyStoreCols(), phase: 'error' }, true, '', gameOf)!;
    expect(failed.row.count).toEqual({ kind: 'attention' });
    const notFound = storeColsRail('steam', status('steam'), { ...emptyStoreCols(), phase: 'not_found' }, true, '', gameOf)!;
    expect(notFound.row.count).toEqual({ kind: 'attention' });
  });
  it('keeps Hidden games while it is on show after a refresh emptied it', () => {
    const st: StoreColsState = { ...okState('gog'), collections: okState('gog').collections.filter((c) => c.kind !== 'hidden'), hiddenKeys: [] };
    expect(storeColsRail('gog', status('gog'), st, true, '', gameOf)!.nested.some((n) => n.id === 'hidden')).toBe(false);
    const on = storeColsRail('gog', status('gog'), st, true, storeHiddenKey('gog'), gameOf)!;
    expect(on.nested.at(-1)).toMatchObject({ id: 'hidden', count: { kind: 'number', n: 0 }, selected: true });
    expect(storeColsFallback(storeHiddenKey('gog'), status('gog'), st)).toBe(storeHiddenKey('gog'));
  });
  it('falls back to the overview or Installed', () => {
    const st = okState('steam');
    expect(storeColsFallback(storeColKey('steam', 'uc-gone'), status('steam'), st)).toBe('store:steam:collections');
    expect(storeColsFallback(storeColKey('steam', 'favorite'), status('steam'), st)).toBe(storeColKey('steam', 'favorite'));
    expect(storeColsFallback(storeColKey('steam', 'favorite'), status('steam'), { ...st, phase: 'loading' })).toBe('store:steam:collections');
    expect(storeColsFallback(storeColsKey('steam'), status('steam', { connection: 'not_connected' }), st)).toBe('store:steam:installed');
    expect(storeColsFallback('all', status('steam'), st)).toBe('all');
  });
});

describe('the overview', () => {
  it('names its state', () => {
    expect(storeColsOverview('steam', status('steam'), okState('steam'))).toBe('ok');
    expect(storeColsOverview('steam', status('steam', { steam: { ...fake.statuses.steam.steam!, client_path: '' } }), okState('steam'))).toBe('noclient');
    expect(storeColsOverview('steam', status('steam'), { ...emptyStoreCols(), phase: 'not_found' })).toBe('nosignin');
    expect(storeColsOverview('gog', status('gog'), { ...emptyStoreCols(), phase: 'error' })).toBe('fail');
    expect(storeColsOverview('gog', status('gog'), emptyStoreCols())).toBe('loading');
    expect(storeColsOverview('gog', status('gog', { owned: 'loading', refreshed_at: 0 }), okState('gog'))).toBe('loading');
    const hidOnly: StoreColsState = { ...okState('gog'), collections: okState('gog').collections.filter((c) => c.kind === 'hidden') };
    expect(storeColsOverview('gog', status('gog'), hidOnly)).toBe('nonehid');
    expect(storeColsOverview('gog', status('gog'), { ...hidOnly, collections: [] })).toBe('none');
  });
  it('counts collections and hidden games; GOG says when', () => {
    const st = okState('steam');
    expect(colsOverviewCount('steam', 'ok', st, 0, 0)).toBe('5 collections · 1 hidden game');
    expect(colsOverviewCount('gog', 'ok', okState('gog'), 1000, 1300)).toBe('3 collections · 1 hidden game · updated 5 min ago');
    expect(colsOverviewCount('steam', 'loading', st, 0, 0)).toBe('Your collections · reading');
    expect(colsOverviewCount('gog', 'loading', st, 0, 0)).toBe('Your collections · loading');
    expect(colsOverviewCount('steam', 'noclient', st, 0, 0)).toBe('Your collections in Steam');
    expect(colsOverviewCount('steam', 'none', { ...st, collections: [] }, 0, 0)).toBe('No collections');
    expect(colsOverviewRefresh('ok')).toBe(true);
    expect(colsOverviewRefresh('fail')).toBe(false);
  });
  it('builds tiles with their lines, the Hidden games tile apart, and searches by name', () => {
    const { tiles, hidden } = colsTiles('steam', okState('steam'), gameOf, '');
    expect(tiles.map((t) => t.name)).toEqual(['Favorites', 'Couch co-op', 'Emulators', 'Installed', 'Weekend list']);
    expect(tiles[1].line).toBe('2 games · 1 installed · 1 not shown');
    expect(tiles[2].line).toBe('No games · 24 not shown');
    expect(tiles[0].star).toBe(true);
    expect(tiles[3]).toMatchObject({ dynamic: true, sub: 'Steam fills it from its filters.' });
    expect(tiles[1].covers.length).toBe(2);
    expect(hidden).toMatchObject({ hidden: true, sub: 'Hidden in Steam. Shown only here.', testId: 'steam-collection-tile-hidden' });
    expect(colsTiles('steam', okState('steam'), gameOf, 'couch').tiles.map((t) => t.name)).toEqual(['Couch co-op']);
    expect(colsTiles('steam', okState('steam'), gameOf, 'couch').hidden).toBeNull();
    expect(colLine([], 0)).toBe('No games');
  });
  it('says each state with its actions, desktop and TV', () => {
    const s = status('steam', { username: 'SamPlays' });
    const none = colsOverviewPanel('steam', 'none', s, 'desktop')!;
    expect(none.actions.map((a) => a.label)).toEqual(['Refresh', 'Open Steam']);
    expect(none.body).toContain('Steam’s Library. Make one');
    const noneTv = colsOverviewPanel('steam', 'none', s, 'tv')!;
    expect(noneTv.actions.map((a) => a.label)).toEqual(['Refresh']);
    expect(noneTv.body).toContain('Steam’s Library, on any device.');
    expect(colsOverviewPanel('gog', 'none', status('gog'), 'desktop')!.body).toContain('GOG.com library and it shows');
    expect(colsOverviewPanel('gog', 'none', status('gog'), 'tv')!.body).toContain('GOG.com library, on any device, and it shows');
    expect(colsOverviewPanel('steam', 'nosignin', s, 'desktop')).toMatchObject({
      title: 'Sign in to Steam on this computer',
      actions: [{ label: 'Check again' }, { label: 'Open Steam' }],
    });
    expect(colsOverviewPanel('steam', 'nosignin', s, 'tv')!.body).toContain('SamPlays hasn’t signed in to Steam here yet');
    expect(colsOverviewPanel('steam', 'noclient', s, 'tv')!.body).toContain('on this PC');
    expect(colsOverviewPanel('steam', 'fail', s, 'desktop')).toMatchObject({ tone: 'err', title: 'Couldn’t read your Steam collections' });
    expect(colsOverviewPanel('gog', 'fail', status('gog'), 'desktop')).toMatchObject({ tone: 'err', title: 'Couldn’t load your collections' });
    expect(colsOverviewPanel('gog', 'ok', status('gog'), 'desktop')).toBeNull();
    expect(colsNoneHidLine('steam', 'desktop')).toBe('No collections yet. Make one in Steam’s Library and it shows here after a refresh.');
  });
});

describe('a collection', () => {
  it('shows its games in order, its header and chips', () => {
    const st = okState('steam');
    const c = findStoreCollection(st, 'uc-7f3a9c')!;
    const v = storeColView(c, gameOf, '');
    expect(v.state).toBe('grid');
    expect(v.all.map((g) => g.key)).toEqual(['steam:9100002', 'steam:9100005']);
    expect(colTitle('steam', c)).toEqual({ title: 'Couch co-op', sub: 'Steam collection', star: false });
    expect(colCount('steam', v, 0, 0)).toBe('2 games · 1 installed');
    expect(colChips('steam', v)).toEqual({ dynamic: false, notShown: '1 not shown', open: null });
    const searched = storeColView(c, gameOf, 'zzz');
    expect(searched.state).toBe('nomatch');
    expect(colNoMatch(c, ' zzz ')).toBe('No games in Couch co-op match “zzz”');
    expect(colSearchable(searched)).toBe(true);
    const one = storeColView(c, gameOf, v.all[0].title.slice(0, 4));
    expect(colMatchCount(one)).toBe('1 of 2 games match');
  });
  it('says the empty states', () => {
    expect(storeColView(col({}), gameOf, '').state).toBe('empty');
    expect(colPanel('gog', storeColView(col({ name: 'co-op', kind: 'tag' }), gameOf, ''), 'desktop')).toMatchObject({
      title: 'co-op is empty',
      body: 'Tag games with it in your GOG.com library. They show here after a refresh.',
    });
    const dyn = storeColView(col({ name: 'Unplayed puzzles', kind: 'dynamic' }), gameOf, '');
    expect(colPanel('steam', dyn, 'desktop')!.title).toBe('Unplayed puzzles has no games right now');
    expect(colSearchable(dyn)).toBe(false);
    const srm = storeColView(col({ name: 'Nintendo Switch', not_shown: 24 }), gameOf, '');
    expect(colPanel('steam', srm, 'desktop')).toMatchObject({
      title: 'No games in Nintendo Switch',
      body: 'It holds 24 items GRID doesn’t list here, like non-Steam shortcuts that Steam ROM Manager adds. GRID shows only Steam games you own.',
      actions: [],
    });
    const hid = storeColView(col({ id: 'hidden', name: 'Hidden games', kind: 'hidden' }), gameOf, '');
    expect(colPanel('gog', hid, 'desktop')).toMatchObject({ title: 'No hidden games', body: 'Games you hide on GOG.com show here, and nowhere else in GRID.' });
    expect(colPanel('steam', storeColView(col({ game_keys: ['steam:9100001'] }), gameOf, ''), 'desktop')).toBeNull();
  });
  it('describes Hidden games and dynamic collections', () => {
    const hid = col({ id: 'hidden', name: 'Hidden games', kind: 'hidden', game_keys: ['steam:9100007'] });
    expect(colTitle('steam', hid).sub).toBe('Steam');
    expect(colDescription('steam', hid)).toBe(
      'Hidden in Steam. They don’t show anywhere else in GRID. To unhide one, use Manage › Remove from Hidden in Steam.',
    );
    expect(colDescription('gog', hid)).toContain('use Unhide on the game in your GOG.com library.');
    expect(colChips('steam', storeColView(hid, gameOf, '')).open).toBe('Open Steam');
    expect(colDescription('steam', col({ kind: 'dynamic' }))).toBe('Steam fills this collection from its filters. Change them in Steam.');
    expect(colDescription('steam', col({}))).toBe('');
    expect(colCount('gog', storeColView(col({ kind: 'tag' }), gameOf, ''), 1000, 1000)).toBe('No games · updated just now');
  });
});

describe('hidden games elsewhere', () => {
  it('counts each list’s hidden games for its chip', () => {
    const hidden = [{ ...gameOf('steam:9100007')!, installed: true }, { ...gameOf('steam:9100004')!, installed: false }];
    expect(hiddenChip('steam', 'installed', hidden)).toEqual({
      text: '1 hidden',
      title: 'Games you hid in Steam don’t show here. Open Hidden games to see them.',
    });
    expect(hiddenChip('gog', 'available', [])).toBeNull();
    expect(hiddenDetailsLine('gog')).toBe('Hidden on GOG.com · shows only in Collections › Hidden games');
  });
  it('words the Open cards', () => {
    expect(openLibraryCard('gog', 'tv')).toEqual({ text: 'Opening your GOG.com library in the browser…', sub: 'It opens over TV mode.' });
    expect(openLibraryCard('steam', 'desktop').text).toBe('Opens Steam’s Library');
  });
});
