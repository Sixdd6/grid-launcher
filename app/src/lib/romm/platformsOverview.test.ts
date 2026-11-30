import { describe, expect, it } from 'vitest';
import { matchingTiles, platformsOverviewCount, platformTiles } from './platformsOverview';
import { rommRailGroup } from './rail';
import { installed, platform, rommStatus } from './fixtures.test-util';

const servers = [
  platform({ id: 1, slug: 'snes', display_name: 'Super Nintendo Entertainment System', rom_count: 4 }),
  platform({ id: 2, slug: 'jaguar', name: 'Atari Jaguar', display_name: 'Atari Jaguar', rom_count: 2 }),
  platform({ id: 3, slug: 'win', name: 'Windows', display_name: 'Windows', rom_count: 1 }),
];
const rows = [
  installed({ title: 'Chrono Trigger', rom_id: 42, cover_small_path: '/c/ct.png' }),
  installed({ title: 'Saturn Bomberman', platform: 'Sega Saturn', platform_slug: 'saturn', rom_id: null, cover_large_path: '/c/sb.png' }),
];
const nested = rommRailGroup(rommStatus(), servers, rows)!.rows.filter((r) => r.parent === 'platforms');

describe('platformTiles', () => {
  const covers = (id: number) => (id === 1 ? ['s1', 's2', 's3', 's4', 's5'] : []);
  const tiles = platformTiles(nested, rows, servers, covers, { 'Super Nintendo Entertainment System': 'snes9x' });

  it('one per platform row, in the rail order, with RomM’s count and the installed count', () => {
    expect(tiles.map((t) => [t.label, t.line])).toEqual([
      ['Atari Jaguar', '2 games on RomM · 0 installed'],
      ['Sega Saturn', '0 games on RomM · 1 installed'],
      ['Super Nintendo Entertainment System', '4 games on RomM · 1 installed'],
      ['Windows', '1 game on RomM · 0 installed'],
    ]);
  });

  it('the server’s first four covers, else the installed games’ covers', () => {
    expect(tiles.find((t) => t.platformId === 1)?.covers).toEqual(['s1', 's2', 's3', 's4']);
    expect(tiles.find((t) => t.label === 'Sega Saturn')?.covers).toEqual(['/c/sb.png']);
    expect(tiles.find((t) => t.label === 'Atari Jaguar')?.covers).toEqual([]);
  });

  it('"No default emulator" only where a system needs one and has none', () => {
    expect(tiles.filter((t) => t.noEmulator).map((t) => t.label)).toEqual(['Atari Jaguar', 'Sega Saturn']);
  });

  it('the header count and the search', () => {
    expect(platformsOverviewCount(nested)).toBe('4 platforms · 7 games on RomM');
    expect(matchingTiles(tiles, 'jag').map((t) => t.label)).toEqual(['Atari Jaguar']);
    expect(matchingTiles(tiles, '')).toHaveLength(4);
  });
});
