// The Library rail's RomM group (plan 0.3, decision 11, RommStorefront
// README "Library rail"). Pure; the desktop and TV rails render it.
import type { InstalledGame, Platform, RommStatus } from '../api';
import { isHiddenLibraryPlatform } from '../library';
import { platformLabel } from '../server/platformLabel';
import { isEmulatorsShelf, platformKeyer, platformRailKey, railSlugs, serverPlatformSlug, type PlatformRailKey } from './platformKey';
import { ROMM_FLAG_TITLES, ROMM_HEADING } from './words';
import { emulatorsRailRow, type EmulatorsLoad } from './emulators';
import {
  colCount,
  colRailTitle,
  colsHoldsTitle,
  colsListed,
  emptyRommCols,
  findCollection,
  parseRommColKey,
  platformsHoldsTitle,
  ROMM_COLS_KEY,
  ROMM_PLATFORMS_KEY,
  rommColKey,
  rommColsFallback,
  type RommColKey,
  type RommColsState,
} from './collections';

/** `romm:discover` is dormant (Discover is removed for now, 2026-11-17): no
 *  row has it, so a remembered one falls back to Installed. */
export type RommRailKey = 'romm:installed' | 'romm:discover' | 'romm:platforms' | 'romm:collections' | RommColKey | PlatformRailKey;

/** The heading's badge: a spinner while connecting, `!` for Can't reach and
 *  Sign-in expired, `off` for not connected. */
export type RommFlag = { text: '!' | 'off' | 'busy'; title: string } | null;

export type RommRailRow = {
  key: RommRailKey;
  /** `emulators`: the server's Emulators platform (RomM › Emulators), a
   *  list of builds rather than games. */
  kind: 'installed' | 'discover' | 'platform' | 'emulators' | 'platforms' | 'collections' | 'collection';
  label: string;
  /** Installed: the installed RomM games. Platform: RomM's game count only
   *  (decision 14; 0 for a platform only installed games have). Emulators:
   *  what this computer can install, `null` while its list loads or failed.
   *  Discover: `null` (no count). */
  count: number | null;
  /** `library-rail-romm-installed`, `library-rail-romm-discover`, `library-rail-platform-<slug>`. */
  testId: string;
  /** `library-rail-count-romm-installed`, `library-rail-count-platform-<slug>`; `null` without a count. */
  countTestId: string | null;
  /** A platform row's slug; `null` otherwise. */
  slug: string | null;
  /** A platform row's server platform (for its id); `null` for an installed-only platform. */
  platform: Platform | null;
  /** The count is a spinner (`loading`) or `!` (`attention`, Collections can't load) instead of a number. */
  countKind?: 'number' | 'loading' | 'attention';
  /** A row nested under Platforms or Collections (2026-11-30): drawn only while that row is open. */
  parent?: 'platforms' | 'collections';
  /** Platforms and Collections: the chevron that folds the rows nested
   *  under it, or `'none'` (nothing to fold: Collections loading, failed or empty). */
  fold?: { open: boolean } | 'none';
  /** Platforms or Collections folded while one of its views is open: the
   *  tooltip ("Showing Platforms › PlayStation"), and the selected fill. */
  holds?: string | null;
  /** The held view's name (TV: "Platforms · PlayStation"). */
  held?: string | null;
  /** A collection's marks: Favourites' star, a smart collection's funnel. */
  marks?: { star: boolean; smart: boolean };
  /** The "Public" caption drawn above this row; `line`: with its hairline (there are collections of your own above). */
  separator?: { line: boolean } | null;
  /** The row's tooltip (someone else's public collection: "Family night · by admin"). */
  title?: string | null;
};

/** Platforms and Collections (2026-11-30): what the rail needs beyond the platforms. */
export type RommRailExtras = {
  collections: RommColsState;
  platformsOpen: boolean;
  collectionsOpen: boolean;
  /** The selected rail key (which view a folded row holds). */
  selected: string;
};

export type RommRailGroup = {
  heading: typeof ROMM_HEADING;
  flag: RommFlag;
  /** In rail order, nested rows included even while folded (the selection may sit on one). */
  rows: RommRailRow[];
  /** The collections: the selection on a collection waits while they load for the first time. */
  collections?: RommColsState;
};

/** The rows the rail draws: nested ones only while their row is open (and, for collections, listed). */
export function drawnRommRows(rows: readonly RommRailRow[]): RommRailRow[] {
  const open = new Map<string, boolean>();
  for (const r of rows) if (r.kind === 'platforms' || r.kind === 'collections') open.set(r.kind, typeof r.fold === 'object' && r.fold.open);
  return rows.filter((r) => r.parent === undefined || open.get(r.parent) === true);
}

/** The installed rows that belong to RomM: source RomM, not the hidden Emulators shelf. */
export function rommInstalledRows(rows: readonly InstalledGame[]): InstalledGame[] {
  return rows.filter((r) => r.source === 'romm' && !isHiddenLibraryPlatform(r.platform));
}

/**
 * Whether RomM is starting up: a probe runs for a stored connection while
 * RomM is not connected yet (the startup restore; also a connect over a
 * stored server). The rail treats it as live: the group shows.
 */
export function rommConnecting(status: Pick<RommStatus, 'connection' | 'busy' | 'server_url'>): boolean {
  return status.connection === 'not_connected' && status.busy && status.server_url !== '';
}

/** Connected, or connecting at startup. */
export function rommLive(status: Pick<RommStatus, 'connection' | 'busy' | 'server_url'>): boolean {
  return status.connection === 'connected' || rommConnecting(status);
}

export function rommFlag(status: RommStatus): RommFlag {
  if (status.connection === 'connected') return null;
  if (rommConnecting(status)) return { text: 'busy', title: ROMM_FLAG_TITLES.connecting };
  if (status.connection === 'unreachable') return { text: '!', title: ROMM_FLAG_TITLES.unreachable };
  if (status.connection === 'expired') return { text: '!', title: ROMM_FLAG_TITLES.expired };
  return { text: 'off', title: ROMM_FLAG_TITLES.off };
}

function byLabel(a: { label: string }, b: { label: string }): number {
  return a.label.localeCompare(b.label, undefined, { sensitivity: 'base' });
}

/**
 * The platform rows while connected: the union of the server's platforms
 * (with games, not the Emulators shelf) and the installed RomM platforms,
 * by label. The label is the server's when known, else the row's platform.
 */
export function rommPlatformRows(platforms: readonly Platform[], installedRows: readonly InstalledGame[]): RommRailRow[] {
  const bySlug = new Map<string, RommRailRow>();
  const rails = railSlugs(platforms);
  for (const p of platforms) {
    if (p.rom_count <= 0 || isEmulatorsShelf(p)) continue;
    const slug = rails.get(p.id) ?? serverPlatformSlug(p);
    if (bySlug.has(slug)) continue;
    bySlug.set(slug, platformRow(slug, platformLabel(p), p.rom_count, p));
  }
  const keyOf = platformKeyer(platforms);
  for (const row of rommInstalledRows(installedRows)) {
    const slug = keyOf(row);
    if (slug === '' || bySlug.has(slug)) continue;
    bySlug.set(slug, platformRow(slug, row.platform, 0, null));
  }
  return [...bySlug.values()].sort(byLabel);
}

function platformRow(slug: string, label: string, count: number, platform: Platform | null): RommRailRow {
  return {
    key: platformRailKey(slug),
    kind: 'platform',
    label,
    count,
    testId: `library-rail-platform-${slug}`,
    countTestId: `library-rail-count-platform-${slug}`,
    slug,
    platform,
  };
}

/**
 * The RomM group, or `null` when it does not show (not connected and no
 * installed RomM games). `platforms`: the server's list while connected
 * (`null` while it loads). The installed count is read from `installedRows`
 * (live), not from `status.installed_count` (a snapshot).
 *
 * - connected: Installed, then the platform rows (with the Emulators row,
 *   sorted among them, when the server has that platform: `emulators` is
 *   its list's load, `null` before one started);
 * - connecting at startup: Installed only (the group shows, spinner flag);
 *
 * Discover is removed for now (2026-11-17, pending its rework): the group
 * has no Discover row, and a stale `romm:discover` selection falls back to
 * Installed (`rommSelectionFallback`).
 * - unreachable, expired, not connected: Installed only.
 */
export function rommRailGroup(
  status: RommStatus,
  platforms: readonly Platform[] | null,
  installedRows: readonly InstalledGame[],
  emulators: EmulatorsLoad | null = null,
  extras: RommRailExtras | null = null,
): RommRailGroup | null {
  const installed = rommInstalledRows(installedRows);
  const live = rommLive(status);
  if (status.connection === 'not_connected' && !live && installed.length === 0) return null;
  const rows: RommRailRow[] = [
    {
      key: 'romm:installed',
      kind: 'installed',
      label: 'Installed',
      count: installed.length,
      testId: 'library-rail-romm-installed',
      countTestId: 'library-rail-count-romm-installed',
      slug: null,
      platform: null,
    },
  ];
  if (status.connection === 'connected' && platforms !== null) {
    const x = extras ?? { collections: emptyRommCols(), platformsOpen: true, collectionsOpen: true, selected: '' };
    // Emulators sits right after Installed (decision 13); every game
    // platform folds under Platforms.
    const emu = emulatorsRailRow(platforms, emulators);
    if (emu !== null) rows.push(emu);
    const platformRows = rommPlatformRows(platforms, installed);
    if (platformRows.length > 0) {
      const held = x.platformsOpen ? undefined : platformRows.find((r) => r.key === x.selected);
      rows.push({
        key: ROMM_PLATFORMS_KEY,
        kind: 'platforms',
        label: 'Platforms',
        count: platformRows.length,
        testId: 'library-rail-romm-platforms',
        countTestId: 'library-rail-count-romm-platforms',
        slug: null,
        platform: null,
        fold: { open: x.platformsOpen },
        holds: held ? platformsHoldsTitle(held.label) : null,
        held: held?.label ?? null,
      });
      rows.push(...platformRows.map((r): RommRailRow => ({ ...r, parent: 'platforms' })));
    }
    rows.push(...collectionRows(x, platforms));
  }
  return { heading: ROMM_HEADING, flag: rommFlag(status), rows, collections: extras?.collections };
}

/** The Collections row and the collections nested under it: yours, then (after the Public caption) other people's. */
function collectionRows(x: RommRailExtras, platforms: readonly Platform[]): RommRailRow[] {
  const st = x.collections;
  const listed = colsListed(st);
  const n = st.own.length + st.public.length;
  const canFold = st.phase === 'ok' && n > 0;
  const sel = parseRommColKey(x.selected);
  const heldCol = sel?.kind === 'one' && (!x.collectionsOpen || !canFold) ? findCollection(st, sel.id) : null;
  const countKind: RommRailRow['countKind'] = st.phase === 'error' ? 'attention' : st.phase === 'ok' ? 'number' : 'loading';
  const out: RommRailRow[] = [
    {
      key: ROMM_COLS_KEY,
      kind: 'collections',
      label: 'Collections',
      count: countKind === 'number' ? n : null,
      countKind,
      testId: 'library-rail-romm-collections',
      countTestId: 'library-rail-count-romm-collections',
      slug: null,
      platform: null,
      fold: canFold ? { open: x.collectionsOpen } : 'none',
      holds: heldCol ? colsHoldsTitle(heldCol.name) : null,
      held: heldCol?.name ?? null,
    },
  ];
  if (!listed) return out;
  const nested = (c: (typeof st.own)[number], others: boolean, separator: RommRailRow['separator']): RommRailRow => {
    const key = rommColKey(c);
    return {
      key,
      kind: 'collection',
      label: c.name,
      count: colCount(st, c, platforms),
      testId: `library-rail-romm-collection-${c.kind}-${c.id}`,
      countTestId: `library-rail-count-romm-collection-${c.kind}-${c.id}`,
      slug: null,
      platform: null,
      parent: 'collections',
      marks: { star: c.is_favorite, smart: c.kind === 'smart' },
      separator,
      title: others ? colRailTitle(c) : null,
    };
  };
  out.push(...st.own.map((c) => nested(c, false, null)));
  out.push(...st.public.map((c, i) => nested(c, true, i === 0 ? { line: st.own.length > 0 } : null)));
  return out;
}

/** Whether `key` is one of the RomM group's keys. */
export function isRommRailKey(key: string): key is RommRailKey {
  return (
    key === 'romm:installed' ||
    key === 'romm:discover' ||
    key === ROMM_PLATFORMS_KEY ||
    parseRommColKey(key) !== null ||
    key.startsWith('platform:')
  );
}

/**
 * The selection after the group changed: `key` itself while it still exists
 * (or is not a RomM key); RomM › Installed when a RomM row disappeared; All
 * games when the whole group is gone.
 */
export function rommSelectionFallback(key: string, group: RommRailGroup | null): string {
  if (!isRommRailKey(key)) return key;
  if (group === null) return 'all';
  if (group.rows.some((r) => r.key === key)) return key;
  // A collection that went away falls back to the Collections overview
  // (while it is there); one still loading waits.
  if (parseRommColKey(key)?.kind === 'one' && group.collections && group.rows.some((r) => r.kind === 'collections')) {
    const to = rommColsFallback(key, group.collections);
    return to === key ? key : ROMM_COLS_KEY;
  }
  return 'romm:installed';
}
