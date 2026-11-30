// Library › RomM › Platforms (RommStorefront README § RomM › Platforms and
// Collections › Platforms overview, decision 14; prototype `rpTile` /
// `trcPlatTile`): one tile per platform row with a strip of its first four
// covers, its name, "4 games on RomM · 1 installed" and, when it has no
// default emulator, "No default emulator". Pure; desktop and TV render it.
import type { InstalledGame, Platform } from '../api';
import { lacksEmulator, nameMatches, platformTileLine, platformsCount } from './collections';
import { platformKeyer } from './platformKey';
import { rommInstalledRows, type RommRailRow } from './rail';

export type RommPlatformTile = {
  key: RommRailRow['key'];
  label: string;
  /** Up to four: the server's first covers, else the installed games' covers; empty: the RomM mark. */
  covers: string[];
  line: string;
  /** No default emulator (not native, not the Emulators shelf). */
  noEmulator: boolean;
  /** The platform's id on the server (`null`: only installed games have it). */
  platformId: number | null;
  testId: string;
};

/**
 * The tiles, in the rail's order. `rows`: the Platforms row's nested
 * platform rows. `coversOf`: a server platform's first covers (empty until
 * they load).
 */
export function platformTiles(
  rows: readonly RommRailRow[],
  installedRows: readonly InstalledGame[],
  serverPlatforms: readonly Platform[],
  coversOf: (platformId: number) => readonly string[],
  defaults: Record<string, string>,
): RommPlatformTile[] {
  const keyOf = platformKeyer(serverPlatforms);
  const bySlug = new Map<string, InstalledGame[]>();
  for (const r of rommInstalledRows(installedRows)) {
    const slug = keyOf(r);
    bySlug.set(slug, [...(bySlug.get(slug) ?? []), r]);
  }
  return rows
    .filter((r) => r.kind === 'platform')
    .map((r) => {
      const local = bySlug.get(r.slug ?? '') ?? [];
      const server = r.platform ? coversOf(r.platform.id) : [];
      const covers = (server.length > 0 ? [...server] : local.map((g) => g.cover_small_path || g.cover_large_path).filter((c) => c !== '')).slice(0, 4);
      return {
        key: r.key,
        label: r.label,
        covers,
        line: platformTileLine(r.count ?? 0, local.length),
        noEmulator: lacksEmulator(r.label, r.platform?.slug ?? r.slug ?? '', defaults),
        platformId: r.platform?.id ?? null,
        testId: `romm-platform-tile-${r.slug ?? ''}`,
      };
    });
}

/** The header's count: "10 platforms · 47 games on RomM" (RomM's counts, not Emulators). */
export function platformsOverviewCount(rows: readonly RommRailRow[]): string {
  const platforms = rows.filter((r) => r.kind === 'platform');
  return platformsCount(platforms.length, platforms.reduce((n, r) => n + (r.count ?? 0), 0));
}

/** The tiles a search keeps (by name). */
export function matchingTiles(tiles: readonly RommPlatformTile[], query: string): RommPlatformTile[] {
  return tiles.filter((t) => nameMatches(t.label, query));
}
