// A store view in the Library (GameStores README, "Header" and "States in
// place of the grid"; prototype `stRenderView`). Pure: what the header says,
// which chips and actions it has, and the panel that replaces the grid.
import type { StoreGame, StoreSource, StoreStatus } from '../api';
import { availBlock, refreshingOwned, type StorePart } from './rail';
import { canBackup, hasCloud, hasInstaller, managedByClient, storeName, storeTool } from './marks';
import { IN_STEAM_LIBRARIES, steamClientMissing } from './steam';
import { agoText, plural, sizeGb, toolSize } from './text';

/** The view's title parts: "GOG" and "· Installed". */
export function storeViewTitle(source: StoreSource, part: StorePart): { title: string; sub: string } {
  return { title: storeName(source), sub: part === 'installed' ? 'Installed' : 'Available' };
}

/**
 * The count line: "3 games · 67.0 GB" (Installed), "5 games you own and
 * haven’t installed · updated 5 min ago" (Available), or the plain line while
 * Available can't list games ("… · loading" while it loads).
 */
export function storeCountLine(
  status: StoreStatus,
  part: StorePart,
  games: readonly StoreGame[],
  nowSeconds: number,
): string {
  if (part === 'installed') {
    const bytes = games.reduce((t, g) => t + g.disk_bytes, 0);
    // Steam: "3 games · 21.1 GB · in your Steam libraries".
    return `${plural(games.length, 'game')} · ${sizeGb(bytes)}${managedByClient(status.source) ? ` · ${IN_STEAM_LIBRARIES}` : ''}`;
  }
  const block = availBlock(status);
  if (block === 'loading') return 'Games you own and haven’t installed · loading';
  if (block !== '') return 'Games you own and haven’t installed';
  return `${plural(games.length, 'game')} you own and haven’t installed · ${refreshingOwned(status) ? 'refreshing' : `updated ${agoText(status.refreshed_at, nowSeconds)}`}`;
}

export type ChipAct = 'settings' | 'sign_in' | null;
export type StoreChip = { text: string; act: ChipAct; warn: boolean; testId: string };

/**
 * The header chips, in the prototype's order: the account (opens Settings ›
 * Stores), Login expired · Sign in again, Not connected · Connect…, Cloud
 * saves: on, and "gogdl not installed".
 */
export function storeChips(status: StoreStatus): StoreChip[] {
  const out: StoreChip[] = [];
  if (status.connection === 'connected') {
    // Steam has no login: its chip names the Steam account.
    const text = managedByClient(status.source) ? `Steam account: ${status.username}` : `Signed in as ${status.username}`;
    out.push({ text, act: 'settings', warn: false, testId: 'store-chip-account' });
  } else if (status.connection === 'expired') {
    out.push({ text: 'Login expired · Sign in again', act: 'sign_in', warn: true, testId: 'store-chip-expired' });
  } else {
    out.push({ text: 'Not connected · Connect…', act: 'settings', warn: false, testId: 'store-chip-off' });
  }
  if (hasCloud(status.source) && status.cloud_saves && status.connection !== 'not_connected') {
    out.push({ text: 'Cloud saves: on', act: null, warn: false, testId: 'store-chip-cloud' });
  }
  const tool = storeTool(status.source);
  if (tool !== null && status.tool.state !== 'installed' && status.connection === 'connected') {
    out.push({ text: `${tool.name} not installed`, act: 'settings', warn: true, testId: 'store-chip-tool' });
  }
  return out;
}

/**
 * The header's actions on the right: Backup all N… (Installed, a store that
 * can back up: GOG), Install from installer… (a store with offline
 * installers: GOG), Refresh (Available). Epic Games has Refresh only.
 */
export function storeHeaderActions(
  status: StoreStatus,
  part: StorePart,
  installedCount: number,
): { backupAll: number; installer: boolean; refresh: boolean; select: boolean } {
  const backup = canBackup(status.source);
  return {
    backupAll: backup && part === 'installed' ? installedCount : 0,
    installer: hasInstaller(status.source),
    refresh: part === 'available' && availBlock(status) === '' && !refreshingOwned(status),
    // Select mode (backups) is offered in a backup store's Installed only.
    select: backup && part === 'installed' && installedCount > 0,
  };
}

export type PanelAct =
  | 'open_available'
  | 'installer'
  | 'refresh'
  | 'connect'
  | 'sign_in'
  | 'install_tool'
  | 'open_settings'
  | 'recheck';

export type PanelAction = { label: string; act: PanelAct; primary: boolean; disabled?: boolean };

export type StorePanel = {
  /** `loading` is the skeleton grid with its line, not a panel. */
  kind: 'panel' | 'loading';
  tone: '' | 'warn' | 'err';
  title: string;
  body: string;
  actions: PanelAction[];
  testId: string;
};

/**
 * What replaces the grid, or `null` when the grid shows: nothing installed,
 * everything installed, not connected, login expired, store tool missing /
 * installing / failed, loading, an owned list that failed. A search with no
 * match is the plain "No … match" line (`noMatchText`), not a panel.
 */
export function storePanel(status: StoreStatus, part: StorePart, games: readonly StoreGame[]): StorePanel | null {
  const name = storeName(status.source);
  const installer = hasInstaller(status.source);
  const panel = (p: Omit<StorePanel, 'kind' | 'tone'> & { tone?: StorePanel['tone'] }): StorePanel => ({
    kind: 'panel',
    tone: p.tone ?? '',
    title: p.title,
    body: p.body,
    actions: p.actions,
    testId: p.testId,
  });
  const managed = managedByClient(status.source);
  if (part === 'installed') {
    if (managed && status.connection !== 'not_connected' && steamClientMissing(status)) {
      return panel({
        title: 'Steam isn’t installed',
        body: 'GRID installs, starts and uninstalls Steam games through the Steam client. Install Steam from your distribution’s software centre or from Steam’s own site, sign in once, then come back.',
        actions: [{ label: 'Check again', act: 'recheck', primary: false }],
        testId: 'store-state-noclient',
      });
    }
    if (games.length > 0) return null;
    return panel({
      title: `No ${name} games installed yet`,
      body: installer
        ? `Install one from Available, or from a ${name} offline installer you downloaded.`
        : managed
          ? 'Install one from Available. Games you install in Steam itself show here too.'
          : 'Install one from Available.',
      actions: [
        { label: 'Open Available', act: 'open_available', primary: true },
        ...(installer ? [{ label: 'Install from installer…', act: 'installer' as const, primary: false }] : []),
      ],
      testId: 'store-state-empty-installed',
    });
  }
  const block = availBlock(status);
  if (block === 'off') {
    return panel({
      title: `${name} isn’t connected`,
      body: `Your installed ${name} games still play. Connect again to see the games you own and install them.`,
      actions: [{ label: `Connect ${name}…`, act: 'connect', primary: true }],
      testId: 'store-state-off',
    });
  }
  if (block === 'expired') {
    return panel({
      tone: 'warn',
      title: `Your ${name} login expired`,
      body: 'Sign in again to see the games you own and install them. Installed games still play.',
      actions: [{ label: 'Sign in again…', act: 'sign_in', primary: true }],
      testId: 'store-state-expired',
    });
  }
  if (block === 'tool') {
    const tool = storeTool(status.source) ?? { name: 'its tool', pkg: '' };
    const size = toolSize(status.tool.size_bytes);
    const busy = status.tool.state === 'installing';
    const failed = status.tool.state === 'failed';
    return panel({
      tone: failed ? 'err' : '',
      title: failed ? `Couldn’t install ${tool.name}` : `${name} needs ${tool.name}`,
      body: failed
        ? toolFailureBody(status.tool.error)
        : `GRID installs and updates ${name} games with ${tool.name} (${tool.pkg}, ${status.tool.license || 'GPL-3.0'}). It’s ${size}.`,
      actions: [
        {
          label: busy ? `Installing ${tool.name}…` : failed ? 'Try again' : `Install ${tool.name} (${size})`,
          act: 'install_tool',
          primary: true,
          disabled: busy,
        },
      ],
      testId: failed ? 'store-state-tool-failed' : busy ? 'store-state-tool-installing' : 'store-state-tool',
    });
  }
  if (block === 'none') {
    return panel({
      title: 'Steam needs your Web API key to list the games you haven’t installed',
      body: 'Installed Steam games show without it. GRID asks Steam for your owned games with your own key, kept in the OS keyring.',
      actions: [{ label: 'Add your key in Settings…', act: 'open_settings', primary: true }],
      testId: 'store-state-nokey',
    });
  }
  if (block === 'bad') {
    // No status code in the words (user decision 1).
    return panel({
      tone: 'err',
      title: 'Steam rejected your Web API key',
      body: 'The key may have been revoked. Make a new key, then paste it in Settings › Game stores.',
      actions: [{ label: 'Open Settings › Game stores', act: 'open_settings', primary: true }],
      testId: 'store-state-badkey',
    });
  }
  if (block === 'private') {
    return panel({
      tone: 'warn',
      title: 'Your Steam game details are private',
      body: 'Steam lists owned games only when the profile’s game details are public. In Steam: your profile › Edit Profile › Privacy Settings › Game details: Public. Then refresh.',
      actions: [
        { label: 'Refresh', act: 'refresh', primary: true },
        { label: 'Open Settings › Game stores', act: 'open_settings', primary: false },
      ],
      testId: 'store-state-private',
    });
  }
  if (block === 'loading') {
    return { kind: 'loading', tone: '', title: `Loading your ${name} games…`, body: '', actions: [], testId: 'store-state-loading' };
  }
  if (block === 'error') {
    return panel({
      tone: 'err',
      title: `Couldn’t load your ${name} games`,
      body: status.owned_error.trim() || 'Try again in a moment.',
      actions: [{ label: 'Refresh', act: 'refresh', primary: true }],
      testId: 'store-state-error',
    });
  }
  if (games.length === 0) {
    return panel({
      title: `Every ${name} game you own is installed`,
      body: 'New games you buy show here after a refresh.',
      actions: [{ label: 'Refresh', act: 'refresh', primary: false }],
      testId: 'store-state-all-installed',
    });
  }
  return null;
}

/**
 * The failed tool install's body. The checksum case is the design's own words;
 * any other reason the backend gives follows "Couldn’t install …".
 */
export function toolFailureBody(error: string): string {
  const e = error.trim();
  if (e === '' || /checksum|sha-?256/i.test(e)) return 'The download didn’t match its checksum, so GRID deleted it. Nothing else changed.';
  return e;
}

/** "No installed GOG games match “x”" / "No GOG games match “x”". */
export function noMatchText(source: StoreSource, part: StorePart, search: string): string {
  const name = storeName(source);
  return part === 'installed' ? `No installed ${name} games match “${search.trim()}”` : `No ${name} games match “${search.trim()}”`;
}

/** Search filters by title (and the store's name, as in the prototype). */
export function storeGameMatches(game: StoreGame, search: string): boolean {
  const q = search.trim().toLowerCase();
  return q === '' || game.title.toLowerCase().includes(q) || storeName(game.source).toLowerCase().includes(q);
}

/** Titles A–Z, the store views' order. */
export function sortStoreGames(games: readonly StoreGame[]): StoreGame[] {
  return [...games].sort((a, b) => a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }));
}
