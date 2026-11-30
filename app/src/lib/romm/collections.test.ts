import { describe, expect, it } from 'vitest';
import type { GameSummary, RommCollection } from '../api';
import {
  colChips,
  colCountLine,
  colDescription,
  colGamesShown,
  colHasGames,
  colMatches,
  colNoEmulator,
  colNoMatch,
  colPanel,
  colsOverview,
  colsOverviewCount,
  colsOverviewPanel,
  colsOverviewRefresh,
  colTile,
  colView,
  emptyRommCols,
  findCollection,
  lacksEmulator,
  noEmulatorChip,
  parseRommColKey,
  platformsCount,
  platformTileLine,
  publicNote,
  rommColKey,
  rommColsFallback,
  sortPublic,
  type RommColsState,
} from './collections';
import { platformGames } from './platformGames';
import { game, installed, platform } from './fixtures.test-util';

const col = (o: Partial<RommCollection>): RommCollection => ({
  id: 1, kind: 'handmade', name: 'Favourites', description: '', rom_count: 0, owner: 'player', is_public: false,
  is_favorite: false, filter_summary: '', covers: [], ...o,
});
const fav = col({ is_favorite: true, rom_count: 4, covers: ['a', 'b', 'c', 'd'] });
const coop = col({ id: 2, name: 'Couch co-op', rom_count: 5, description: 'Two controllers, one sofa.' });
const jag = col({ id: 3, name: 'Jaguar oddities', is_public: true, rom_count: 2 });
const top = col({ id: 3, kind: 'smart', name: 'Top rated', owner: 'admin', is_public: true, filter_summary: 'Rating 90 or higher', rom_count: 5 });
const family = col({ id: 8, name: 'Family night', owner: 'admin', is_public: true, rom_count: 5, covers: ['own'] });
const state = (o: Partial<RommColsState> = {}): RommColsState => ({ ...emptyRommCols(), phase: 'ok', own: [fav, coop, jag], public: [family, top], refreshedAt: 100, ...o });

const snes = platform({ id: 1 });
const emus = platform({ id: 9, slug: 'emulators', name: 'Emulators', display_name: 'Emulators' });
const jaguar = platform({ id: 4, slug: 'jaguar', name: 'Atari Jaguar', display_name: 'Atari Jaguar' });
const win = platform({ id: 5, slug: 'win', name: 'Windows', display_name: 'Windows' });
const platforms = [snes, emus, jaguar, win];

describe('keys', () => {
  it('keys on kind and id: a handmade and a smart collection may share an id', () => {
    expect(rommColKey(jag)).toBe('romm:collection:handmade:3');
    expect(rommColKey(top)).toBe('romm:collection:smart:3');
    expect(parseRommColKey('romm:collection:smart:3')).toEqual({ kind: 'one', id: 'smart:3' });
    expect(parseRommColKey('romm:collections')).toEqual({ kind: 'all' });
    expect(parseRommColKey('romm:platforms')).toBeNull();
    expect(findCollection(state(), 'smart:3')?.name).toBe('Top rated');
  });
});

describe('order', () => {
  it('public ones by name, then owner, without case', () => {
    const a = col({ id: 1, name: 'shelf', owner: 'zed' });
    const b = col({ id: 2, name: 'Shelf', owner: 'alex' });
    const c = col({ id: 3, name: 'Arcade', owner: 'm' });
    expect(sortPublic([a, b, c]).map((x) => x.id)).toEqual([3, 2, 1]);
  });
});

describe('the Platforms overview words', () => {
  it('counts and tile lines', () => {
    expect(platformsCount(10, 47)).toBe('10 platforms · 47 games on RomM');
    expect(platformsCount(1, 1)).toBe('1 platform · 1 game on RomM');
    expect(platformTileLine(4, 1)).toBe('4 games on RomM · 1 installed');
  });
  it('no default emulator: needs one and has none; native and the Emulators shelf never', () => {
    expect(lacksEmulator('Atari Jaguar', 'jaguar', {})).toBe(true);
    expect(lacksEmulator('Super Nintendo Entertainment System', 'snes', { 'Super Nintendo Entertainment System': 'snes9x' })).toBe(false);
    expect(lacksEmulator('Super Nintendo Entertainment System', 'snes', { 'Super Nintendo Entertainment System': '<none>' })).toBe(true);
    expect(lacksEmulator('Windows', 'win', {})).toBe(false);
    expect(lacksEmulator('Emulators', 'emulators', {})).toBe(false);
  });
});

describe('the Collections overview', () => {
  it('states: loading, can’t load, none, ok', () => {
    expect(colsOverview(emptyRommCols())).toBe('loading');
    expect(colsOverview(state({ phase: 'loading' }))).toBe('loading');
    expect(colsOverview(state({ phase: 'error' }))).toBe('fail');
    expect(colsOverview(state({ own: [], public: [] }))).toBe('none');
    expect(colsOverview(state())).toBe('ok');
  });

  it('count lines', () => {
    const now = 220;
    expect(colsOverviewCount(state(), now, 'romm.home.lan')).toBe('3 yours · 2 public · updated 2 min ago');
    expect(colsOverviewCount(state({ own: [] }), now, 'h')).toBe('2 public · updated 2 min ago');
    expect(colsOverviewCount(state({ own: [], public: [] }), now, 'h')).toBe('No collections · updated 2 min ago');
    expect(colsOverviewCount(state({ phase: 'loading' }), now, 'h')).toBe('Your collections · loading');
    expect(colsOverviewCount(state({ phase: 'error' }), now, 'romm.home.lan')).toBe('Your collections on romm.home.lan');
    expect(colsOverviewRefresh(state({ phase: 'error' }))).toBe(false);
    expect(colsOverviewRefresh(state({ own: [], public: [] }))).toBe(true);
  });

  it('tiles: own cover alone, star, smart line, by owner, Public on your own public one, rule or description', () => {
    const s = state();
    expect(colTile(s, family, platforms)).toMatchObject({ covers: ['own'], one: true, line: '5 games · by admin', sub: '', testId: 'romm-collection-tile-handmade-8' });
    expect(colTile(s, top, platforms)).toMatchObject({ smart: true, line: '5 games · by admin', sub: 'Rating 90 or higher' });
    expect(colTile(s, jag, platforms)).toMatchObject({ line: '2 games · Public' });
    expect(colTile(s, fav, platforms)).toMatchObject({ star: true, one: false, covers: ['a', 'b', 'c', 'd'] });
    expect(colTile(s, coop, platforms).sub).toBe('Two controllers, one sofa.');
    expect(colTile(s, col({ id: 9, name: 'Next' }), platforms).line).toBe('No games');
  });

  it('search: by name, and owner for someone else’s', () => {
    const s = state();
    expect(colMatches(s, family, 'ADMIN')).toBe(true);
    expect(colMatches(s, coop, 'player')).toBe(false);
    expect(colMatches(s, coop, 'couch')).toBe(true);
  });

  it('panels: none (desktop: Open RomM; TV: none of it), can’t load with Retry', () => {
    const none = colsOverviewPanel(state({ own: [], public: [] }), 'desktop', 'h');
    expect(none?.title).toBe('No collections yet');
    expect(none?.actions.map((a) => a.act)).toEqual(['refresh', 'open_romm']);
    const tv = colsOverviewPanel(state({ own: [], public: [] }), 'tv', 'h');
    expect(tv?.actions.map((a) => a.act)).toEqual(['refresh']);
    expect(tv?.body).toContain('on any device');
    const fail = colsOverviewPanel(state({ phase: 'error' }), 'desktop', 'romm.home.lan');
    expect(fail).toMatchObject({ tone: 'err', title: 'Couldn’t load your collections', body: 'GRID couldn’t reach romm.home.lan. Check your connection and try again.' });
    expect(colsOverviewPanel(state({ phase: 'error' }), 'tv', 'h')?.body).toContain('Check the connection');
    expect(colsOverviewPanel(state(), 'desktop', 'h')).toBeNull();
    expect(publicNote('romm.home.lan', 'desktop')).toBe('Shared by other people on romm.home.lan.');
  });
});

describe('a collection', () => {
  const g1 = game({ id: 1, name: 'Alpha', platform_id: 1 });
  const g2 = game({ id: 2, name: 'Beta', platform_id: 4, platform_display_name: 'Atari Jaguar' });
  const emu = game({ id: 3, name: 'RetroArch', platform_id: 9, platform_display_name: 'Emulators' });
  const rows = [installed({ rom_id: 1, title: 'Alpha' }), installed({ rom_id: 77, title: 'Elsewhere' })];

  const viewOf = (s: RommColsState, c: RommCollection, games: GameSummary[], q = '') => {
    const split = colGamesShown(games, platforms);
    const merged = platformGames(split.shown, rows, 'https://romm.home.lan').filter((i) => i.kind === 'server');
    return colView(s, c, merged, split.hidden, (i) => i.kind === 'server' && i.game.name.toLowerCase().includes(q));
  };

  it('leaves emulator files out and counts them; matches every installed RomM row, but only its own games show', () => {
    const s = state({ games: { 'handmade:2': { phase: 'ok', games: [g1, g2, emu] } } });
    const v = viewOf(s, coop, [g1, g2, emu]);
    expect(v.state).toBe('grid');
    expect(v.all.map((i) => (i.kind === 'server' ? i.game.id : 0))).toEqual([1, 2]);
    expect(v.installed).toBe(1);
    expect(v.hidden).toBe(1);
    expect(colCountLine(v)).toBe('2 games · 1 installed');
    expect(colChips(v, 'h').hidden?.text).toBe('1 not shown');
    expect(colDescription(v)).toBe('Two controllers, one sofa.');
    expect(colHasGames(v)).toBe(true);
  });

  it('someone else’s: "by admin"; smart: the rule chip, no description; your own public: the Public chip', () => {
    const s = state({ games: { 'smart:3': { phase: 'ok', games: [g1] }, 'handmade:3': { phase: 'ok', games: [g2] } } });
    const t = viewOf(s, top, [g1]);
    expect(colCountLine(t)).toBe('1 game · 1 installed · by admin');
    expect(colChips(t, 'h').smart?.rule).toBe('Rating 90 or higher');
    expect(colChips(t, 'h').public).toBeNull();
    expect(colDescription(t)).toBe('');
    const j = viewOf(s, jag, [g2]);
    expect(colChips(j, 'romm.home.lan').public?.title).toBe('Other people on romm.home.lan can see this collection. Change it in RomM’s web app.');
  });

  it('loading, can’t load, empty (yours / someone else’s / smart), no match', () => {
    expect(viewOf(state(), coop, []).state).toBe('loading');
    expect(colCountLine(viewOf(state(), family, []))).toBe('Loading…');
    const failed = viewOf(state({ games: { 'handmade:8': { phase: 'error', games: null } } }), family, []);
    expect(failed.state).toBe('fail');
    expect(colCountLine(failed)).toBe('A RomM collection · by admin');
    expect(colPanel(failed, 'desktop', 'h')).toMatchObject({ tone: 'err', title: 'Couldn’t load Family night' });
    const next = col({ id: 4, name: 'To play next' });
    const s = state({ own: [next], games: { 'handmade:4': { phase: 'ok', games: [] }, 'handmade:8': { phase: 'ok', games: [] }, 'smart:3': { phase: 'ok', games: [] } } });
    expect(colPanel(viewOf(s, next, []), 'desktop', 'h')).toMatchObject({ title: 'To play next is empty', body: 'Add games to it in RomM’s web app. They show here after a refresh.' });
    expect(colPanel(viewOf(s, family, []), 'tv', 'h')?.body).toBe('admin hasn’t added games to it yet.');
    expect(colPanel(viewOf(s, top, []), 'desktop', 'h')).toMatchObject({
      title: 'Top rated has no games right now',
      body: 'RomM fills it from its rules: Rating 90 or higher. Games show here when they match.',
    });
    const s2 = state({ games: { 'handmade:2': { phase: 'ok', games: [g1] } } });
    const nm = viewOf(s2, coop, [g1], 'zzz');
    expect(nm.state).toBe('nomatch');
    expect(colCountLine(nm, true)).toBe('0 of 1 game match');
    expect(colNoMatch('Family night', ' fox ')).toBe('No games in Family night match “fox”');
  });

  it('systems without a default emulator, in a chip for a mix', () => {
    expect(colNoEmulator([g1, g2, emu], platforms, { 'Super Nintendo Entertainment System': 'snes9x' })).toEqual(['Atari Jaguar']);
    expect(noEmulatorChip(['Atari Jaguar'])).toBe('No default emulator: Atari Jaguar');
    expect(noEmulatorChip(['A', 'B'])).toBe('No default emulator: A, B');
    expect(noEmulatorChip(['A', 'B', 'C'])).toBe('No default emulator: 3 systems');
  });

  it('the selection: a collection that went away → the overview; loading waits', () => {
    expect(rommColsFallback('romm:collection:handmade:99', state())).toBe('romm:collections');
    expect(rommColsFallback('romm:collection:handmade:2', state())).toBe('romm:collection:handmade:2');
    expect(rommColsFallback('romm:collection:handmade:2', state({ phase: 'loading', own: [], public: [] }))).toBe('romm:collection:handmade:2');
    expect(rommColsFallback('romm:collection:handmade:2', state({ phase: 'error' }))).toBe('romm:collections');
    expect(rommColsFallback('all', state())).toBe('all');
  });
});
