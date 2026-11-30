// The desktop's store screens: which store dialog is open (Details, Install,
// Game Settings, the cloud conflict prompt, the offline installer, a GOG
// backup) and the actions their buttons run, with the notification cards
// they raise. Desktop only: TV mode (lib/tv) has its own; both read the pure
// modules in `gamestores/` and the rune store `stores/gameStores.svelte.ts`.
import { openLibraryCard, type ColsSource } from '../storeCollections';
import {
  api,
  type DownloadEntry,
  type DriveStoreGame,
  type StoreCloudState,
  type StoreGame,
  type StoreNotice,
  type StoreNoticeAction,
  type StoreSource,
} from '../../api';
import { toLaunchFailure } from '../../launchError';
import { gameStores, clearLoginError, onStoreLogin, onStoreNotice, refreshLibrary, setLoginError } from '../../stores/gameStores.svelte';
import { isItchGameRow, itchLoginErrorOf, itchSignInCard, itchSignInError, itchWizardCard, ITCH_OPENING } from '../itch';
import { sessions } from '../../stores/sessions.svelte';
import { navigation } from '../../stores/navigation.svelte';
import { jumpToRail, selectRail } from '../../library/selection.svelte';
import { pushToast, TOAST_DURATION_MS } from '../../stores/toasts.svelte';
import { downloads, onSnapshot } from '../../stores/downloads.svelte';
import { hasStoreCloud, managedByClient } from '../marks';
import { steamClientMissing } from '../steam';
import {
  cancelledNotice,
  stoppedWaitingNotice,
  connectedNotice,
  dlcQueuedNotice,
  dlcRemovedNotice,
  installerFailedNotice,
  keptLocalNotice,
  launchFailedNotice,
  launchingNotice,
  loginFailedNotice,
  noticeActionLabel,
  noticeCard,
  queuedNotice,
  refusedNotice,
  restoredCloudNotice,
  signInToInstallNotice,
  steamClientFoundNotice,
  steamInstallNotice,
  steamKeyRemovedNotice,
  steamMissingNotice,
  steamRunningNotice,
  steamStartNotice,
  steamUninstallNotice,
  steamVerifyNotice,
  stoppedNotice,
  syncingNotice,
  toolNeededNotice,
  updateQueuedNotice,
  verifyingNotice,
  wizardNotice,
  type StoreCard,
} from '../notices';
import { storeRailKey } from '../rail';
import { ITCH_COLS_FOLD, ITCH_COLS_KEY, ITCH_KEY_SWITCHED, itchBuyCard } from '../itchCollections';
import { setRailGroupClosed } from '../../stores/uiSettings.svelte';
import type { StoreTab } from '../details';

export type DetailsOpen = {
  key: string;
  tab: StoreTab;
  /** Opened from a backup drive's grid. */
  drive?: { key: string; name: string; label: string; game: DriveStoreGame } | null;
};

type UiState = {
  details: DetailsOpen | null;
  install: StoreGame | null;
  conflict: { game: StoreGame; state: StoreCloudState; launch: boolean } | null;
  settings: StoreGame | null;
  installer: boolean;
  backup: { keys: string[]; title: string; onQueued?: () => void } | null;
  /** Games whose "Sync now" is running. */
  syncing: string[];
  /** The Settings › Game stores card to scroll to and outline for a moment (itch.io's every other way in). */
  flash: StoreSource | null;
  /** The itch.io card opens its API key form in place (Collections › Use an API key). */
  itchKeyForm: boolean;
};

const ui = $state<UiState>({ details: null, install: null, conflict: null, settings: null, installer: false, backup: null, syncing: [], flash: null, itchKeyForm: false });

export const storeUi = {
  get details() {
    return ui.details;
  },
  get install() {
    return ui.install;
  },
  get conflict() {
    return ui.conflict;
  },
  get settings() {
    return ui.settings;
  },
  get installer() {
    return ui.installer;
  },
  get backup() {
    return ui.backup;
  },
  isSyncing(key: string): boolean {
    return ui.syncing.includes(key);
  },
  get flash() {
    return ui.flash;
  },
  get itchKeyForm() {
    return ui.itchKeyForm;
  },
};

// ── Cards ──────────────────────────────────────────────────────────────

/** Shows a store card, with its one action button on the desktop. */
export function showCard(card: StoreCard, source: StoreSource | null = 'gog'): void {
  const action = card.action;
  pushToast(card.text, card.error ? 'error' : 'success', TOAST_DURATION_MS, {
    sub: card.sub,
    ...(action ? { desktopAction: { label: noticeActionLabel(action, source), run: () => runNoticeAction(action, source) } } : {}),
  });
}

function errText(err: unknown): string {
  return err instanceof Error ? err.message : typeof err === 'string' ? err : String((err as { message?: unknown })?.message ?? err);
}

/** What a card's action button does. */
export function runNoticeAction(action: StoreNoticeAction, source: StoreSource | null): void {
  const src = source ?? 'gog';
  switch (action.kind) {
    case 'play': {
      const g = action.key ? gameStores.game(action.key) : null;
      if (g) void playStore(g);
      return;
    }
    case 'open_downloads':
      navigation.go('downloads');
      return;
    case 'try_again':
      // itch.io's error cards start the browser step again (prototype `itStart`).
      if (src === 'itch') void itchSignInBrowser();
      else void signIn(src);
      return;
    case 'sign_in':
      void signIn(src);
      return;
    case 'install_tool':
      void installTool(src);
      return;
    case 'show_updates':
      selectRail('updates');
      navigation.go('library');
      return;
    case 'install_base': {
      const g = action.key ? gameStores.game(action.key) : null;
      if (g) openInstall(g);
      else navigation.go('downloads');
      return;
    }
    case 'open_settings':
      navigation.goSettings('stores');
      return;
  }
}

const itchOpeningNotice = (): StoreCard => ({ text: ITCH_OPENING, error: false, action: null });

// ── Opening and closing ────────────────────────────────────────────────

export function openStoreDetails(key: string, tab: StoreTab = 'overview', drive: DetailsOpen['drive'] = null): void {
  ui.details = { key, tab, drive };
}

export function closeStoreDetails(): void {
  ui.details = null;
}

export function openInstaller(): void {
  ui.installer = true;
}

export function closeInstaller(): void {
  ui.installer = false;
}

export function openGameSettings(game: StoreGame): void {
  ui.settings = game;
}

export function closeGameSettings(): void {
  ui.settings = null;
}

export function closeInstall(): void {
  ui.install = null;
}

export function closeConflict(): void {
  ui.conflict = null;
}

export function openStoreBackup(keys: string[], title: string, onQueued?: () => void): void {
  ui.backup = { keys, title, onQueued };
}

export function closeStoreBackup(): void {
  ui.backup = null;
}

/** Library › GOG › Installed (Settings › Stores' "Show in Library"). */
export function showInLibrary(source: StoreSource, part: 'installed' | 'available' = 'installed'): void {
  jumpToRail(storeRailKey(source, part));
  navigation.go('library');
}

// ── Actions ────────────────────────────────────────────────────────────

/** Install / Install…: the dialog, or the card that says why it can't open. Steam has no dialog: Steam's own window opens. */
export function openInstall(game: StoreGame): void {
  if (managedByClient(game.source)) {
    void steamInstall(game);
    return;
  }
  const status = gameStores.status(game.source);
  if (game.not_supported !== '') {
    openStoreDetails(game.key);
    return;
  }
  if (status === null || status.connection !== 'connected') {
    showCard(signInToInstallNotice(game.source, game.title), game.source);
    return;
  }
  if (status.tool.state !== 'installed') {
    showCard(toolNeededNotice(game.source), game.source);
    return;
  }
  ui.install = game;
}

/** Whether a launch was refused for a cloud save conflict (`launch_game_key`'s store branch). */
export function isCloudConflict(err: unknown): boolean {
  return toLaunchFailure(err).code === 'store_cloud_conflict' || (err as { code?: unknown })?.code === 'store_cloud_conflict';
}

/**
 * Play: "Syncing cloud saves for … " then "Launching …". A conflict opens
 * "Which save should … use?" before the game starts.
 */
export async function playStore(game: StoreGame): Promise<void> {
  if (managedByClient(game.source)) {
    await playSteam(game);
    return;
  }
  const status = gameStores.status(game.source);
  const cloudOn = hasStoreCloud(game.source) && (status?.cloud_saves ?? false) && game.cloud !== 'off' && game.cloud !== 'none';
  if (cloudOn && game.cloud !== 'conflict') showCard(syncingNotice(game.title));
  try {
    await api.launchGameKey(game.key);
    showCard(launchingNotice(game.title));
  } catch (err) {
    if (isCloudConflict(err)) {
      try {
        const state = await api.storeCloudState(game.key);
        ui.conflict = { game, state, launch: true };
      } catch (e) {
        showCard(launchFailedNotice(game.title, errText(e)));
      }
      return;
    }
    showCard(launchFailedNotice(game.title, toLaunchFailure(err).message));
  }
}

export async function stopStore(game: StoreGame): Promise<void> {
  // "Running in Steam": GRID can't stop a game Steam runs.
  if (managedByClient(game.source)) {
    showCard(steamRunningNotice(game.title));
    return;
  }
  const s = sessions.sessionForKey(game.key);
  if (!s) return;
  try {
    await api.stopGame(s.id);
    showCard(stoppedNotice(game.title));
  } catch (err) {
    showCard(refusedNotice(`Couldn’t stop ${game.title}`, errText(err)));
  }
}

/** Keep this computer's save / Use the cloud save; a launch prompt then starts the game. */
export async function resolveConflict(choice: 'upload' | 'download'): Promise<void> {
  const c = ui.conflict;
  if (!c) return;
  ui.conflict = null;
  await resolveCloud(c.game, choice);
  if (c.launch) await playStore({ ...c.game, cloud: 'synced' });
}

export async function resolveCloud(game: StoreGame, choice: 'upload' | 'download'): Promise<StoreCloudState | null> {
  try {
    const state = await api.storeCloudResolve(game.key, choice);
    showCard(choice === 'upload' ? keptLocalNotice(game.title) : restoredCloudNotice(game.title));
    return state;
  } catch (err) {
    showCard(refusedNotice(`Couldn’t sync ${game.title}’s cloud saves`, errText(err)));
    return null;
  }
}

/** Opens the conflict from Details (no launch after). */
export function openConflict(game: StoreGame, state: StoreCloudState): void {
  ui.conflict = { game, state, launch: false };
}

export async function syncNow(game: StoreGame): Promise<StoreCloudState | null> {
  ui.syncing = [...ui.syncing, game.key];
  try {
    return await api.storeCloudSync(game.key);
  } catch (err) {
    showCard(refusedNotice(`Couldn’t sync ${game.title}’s cloud saves`, errText(err)));
    return null;
  } finally {
    ui.syncing = ui.syncing.filter((k) => k !== game.key);
  }
}

async function run(what: string, fn: () => Promise<unknown>, ok?: StoreCard): Promise<boolean> {
  try {
    await fn();
    if (ok) showCard(ok);
    return true;
  } catch (err) {
    showCard(refusedNotice(what, errText(err)));
    return false;
  }
}

export const updateStore = (g: StoreGame) => run(`Couldn’t update ${g.title}`, () => api.storeUpdate(g.key), updateQueuedNotice(g.title));
export const repairStore = (g: StoreGame) => run(`Couldn’t verify ${g.title}`, () => api.storeRepair(g.key), verifyingNotice(g.title));
export const uninstallStore = (g: StoreGame) => run(`Couldn’t uninstall ${g.title}`, () => api.storeUninstall(g.key));
export const installDlc = (g: StoreGame, id: string, title: string) =>
  run(`Couldn’t install ${title}`, () => api.storeInstallDlc(g.key, id), dlcQueuedNotice(title));
export const removeDlc = (g: StoreGame, id: string, title: string) =>
  run(`Couldn’t remove ${title}`, () => api.storeRemoveDlc(g.key, id), dlcRemovedNotice(title));

export async function cancelStoreJob(e: DownloadEntry, title: string): Promise<void> {
  if (await run(`Couldn’t cancel ${title}`, () => api.cancelInstall(e.id))) showCard(cancelledNotice(title));
}

/**
 * Connect… / Sign in again…: the login window opens; the outcome is a
 * `store-login` event. itch.io has no login window: every way in opens
 * Settings › Game stores at the itch.io card (scrolled into view and
 * outlined for a moment), where the person picks the browser or an API key
 * (designer decision 2). Nothing opens the browser from here.
 */
export async function signIn(source: StoreSource): Promise<void> {
  if (source === 'itch') {
    focusStoreCard(source);
    return;
  }
  clearLoginError(source);
  await run('Couldn’t open the sign-in window', () => api.storeConnect(source));
}

/** Opens Settings › Game stores with `source`'s card outlined (Details and the install dialog close). */
export function focusStoreCard(source: StoreSource): void {
  ui.details = null;
  ui.install = null;
  ui.settings = null;
  ui.flash = source;
  navigation.goSettings('stores');
}

/** The outline has shown: forget it. */
export function clearStoreCardFlash(): void {
  ui.flash = null;
}

// ── itch.io: collections (ItchStore README § Collections) ──────────────

/**
 * Use an API key (the Collections note): Settings › Game stores with the
 * itch.io card outlined and its key form open in place (designer decision 21).
 */
export function openItchKeyForm(): void {
  ui.itchKeyForm = true;
  focusStoreCard('itch');
}

/** The itch.io card opened its key form. */
export function clearItchKeyForm(): void {
  ui.itchKeyForm = false;
}

/** Library › itch.io › Collections (the "itch.io now uses your API key" card's Show collections). */
export function showItchCollections(): void {
  setRailGroupClosed(ITCH_COLS_FOLD, false);
  jumpToRail(ITCH_COLS_KEY);
  navigation.go('library');
}

/** Opens an itch.io page in the browser (Buy on itch.io, Open itch.io); a refusal is a card. */
export async function openItchPage(url: string): Promise<void> {
  try {
    await api.itchOpenPage(url);
  } catch (err) {
    showCard(refusedNotice('Couldn’t open itch.io', errText(err)), 'itch');
  }
}

/** Open Steam / Open GOG.com (Collections, Hidden games): Steam's Library, or the GOG.com library in the browser, with its card. */
export async function openStoreLibrary(source: ColsSource): Promise<void> {
  try {
    await api.storeOpenLibrary(source);
    showCard({ text: openLibraryCard(source, 'desktop').text, error: false, action: null }, source);
  } catch (err) {
    showCard(refusedNotice(source === 'steam' ? 'Couldn’t open Steam' : 'Couldn’t open GOG.com', errText(err)), source);
  }
}

/** Buy on itch.io: the game's page in the browser, with its card. */
export function buyOnItch(title: string, url: string): void {
  showCard({ text: itchBuyCard(title, 'desktop').text, error: false, action: null }, 'itch');
  void openItchPage(url);
}

/**
 * An API key is replacing a browser sign-in: its `store-login` shows "itch.io
 * now uses your API key" · Show collections instead of "Connected to itch.io
 * as …". Set before the key goes out (the event may come before or after the
 * command answers); cleared when the outcome is known.
 */
let itchKeySwitching = false;
export function setItchKeySwitching(on: boolean): void {
  itchKeySwitching = on;
}

function itchKeySwitchedCard(): void {
  pushToast(ITCH_KEY_SWITCHED, 'success', TOAST_DURATION_MS, { desktopAction: { label: 'Show collections', run: showItchCollections } });
}

// ── itch.io: the browser sign-in and the API key (the itch.io card) ─────

/**
 * Sign in with itch.io: GRID opens itch.io in the browser and the card waits
 * ("Opening itch.io in your browser…"). Answers `null` when the browser step
 * started, else the reason it didn't (port 41275 busy: nothing opened).
 */
export async function itchSignInBrowser(): Promise<string | null> {
  clearLoginError('itch');
  try {
    await api.itchOpenLoginBrowser();
    showCard(itchOpeningNotice(), 'itch');
    return null;
  } catch (err) {
    const why = itchLoginErrorOf(err);
    setLoginError('itch', why.message, why.code);
    return why.message;
  }
}

/** Cancel: GRID stops waiting for the browser (`store-login` `cancelled`). */
export async function itchCancelSignIn(): Promise<void> {
  try {
    await api.itchCancelLogin();
  } catch {
    // Nothing was waiting.
  }
}

/**
 * Connect (the API key form): `null` once connected, else the reason and the
 * backend's code (`key_rejected`, `key_network`, …). The key is never kept.
 * Its failed `store-login` comes `via: 'api_key'`, so it raises no card and
 * leaves the card's sign-in line alone: the form says why.
 */
export async function itchSignInKey(key: string): Promise<{ message: string; code: string } | null> {
  clearLoginError('itch');
  try {
    await api.itchLoginApiKey(key);
    return null;
  } catch (err) {
    return itchLoginErrorOf(err);
  }
}

export const installTool = (source: StoreSource) => run('Couldn’t install the store tool', () => api.storeInstallTool(source));

/**
 * Refresh. Steam's still-private answer ("Steam still lists no games…") is the
 * backend's `store-notice`: the request always goes out, so a profile made
 * public since the last look refreshes instead of being refused here.
 */
export async function refreshStore(source: StoreSource): Promise<boolean> {
  return run('Couldn’t refresh the store', () => api.storeRefresh(source));
}

// ── Steam: everything goes through the Steam client ─────────────────────

/** Install in Steam: Steam's window opens; the Downloads row follows Steam's install. */
export async function steamInstall(game: StoreGame): Promise<void> {
  if (steamClientMissing(gameStores.status(game.source))) {
    showCard(steamMissingNotice(), game.source);
    return;
  }
  await run(`Couldn’t install ${game.title}`, () => api.steamOpen(game.key, 'install'), steamInstallNotice(game.title));
}

/**
 * Stop waiting (a Steam row that still waits for Steam to start the
 * download): the row ends "Not installed · you stopped waiting for Steam" and
 * GRID stops watching; the background scan still adopts the game if Steam
 * installs it later.
 */
export const steamStopWaiting = (e: DownloadEntry) =>
  run(`Couldn’t stop waiting for ${e.title}`, () => api.steamStopWaiting(e.id), stoppedWaitingNotice(e.title));

export const steamVerify = (g: StoreGame) => run(`Couldn’t verify ${g.title}`, () => api.steamOpen(g.key, 'validate'), steamVerifyNotice(g.title));
export const steamUninstall = (g: StoreGame) => run(`Couldn’t uninstall ${g.title}`, () => api.steamOpen(g.key, 'uninstall'), steamUninstallNotice(g.title));

/** Play: "Starting … through Steam…"; Steam starts it, and GRID watches the session. */
async function playSteam(game: StoreGame): Promise<void> {
  try {
    await api.launchGameKey(game.key);
    showCard(steamStartNotice(game.title), game.source);
  } catch (err) {
    const why = toLaunchFailure(err).message.trim();
    showCard(why === '' ? launchFailedNotice(game.title, '') : refusedNotice(why, ''), game.source);
  }
}

/** Check again: finds the Steam client again; "Steam client found" when it is there now. */
export async function steamRecheck(): Promise<void> {
  if (!(await run('Couldn’t look for Steam', () => api.steamRecheckClient()))) return;
  await refreshLibrary('steam');
  if (!steamClientMissing(gameStores.status('steam'))) showCard(steamClientFoundNotice(), 'steam');
}

/** Remove (the saved key): the store stays connected with its installed games only. */
export async function steamRemoveKey(): Promise<boolean> {
  return run('Couldn’t remove your Web API key', () => api.steamRemoveKey(), steamKeyRemovedNotice());
}

export async function queueInstall(game: StoreGame, fn: () => Promise<void>): Promise<boolean> {
  return run(`Couldn’t install ${game.title}`, fn, queuedNotice(game.title));
}

// ── App-lifetime wiring: store-notice, store-login and the RomM installer cards ──

/** The installer-phase cards Downloads rows earn (the wizard wait; RomM archive failures). */
export function installerCards(prev: ReadonlyMap<number, DownloadEntry>, entries: readonly DownloadEntry[]): StoreCard[] {
  const out: StoreCard[] = [];
  for (const e of entries) {
    const before = prev.get(e.id);
    if (before === undefined) continue;
    // An itch.io setup program that couldn't run silently opened its window
    // (the backend sends no card for it).
    if (isItchGameRow(e) && e.phase === 'installer_wizard' && before.phase !== 'installer_wizard' && e.status !== 'failed') {
      out.push(itchWizardCard(e.title));
      continue;
    }
    // Store rows' cards come from the backend's `store-notice`; only RomM
    // installs that run a GOG installer are worded here.
    if (e.job !== 'game') continue;
    if (e.phase === 'installer_wizard' && before.phase !== 'installer_wizard' && e.status !== 'failed') {
      out.push(wizardNotice(e.title, false));
    }
    if (e.status === 'failed' && before.status !== 'failed') {
      const c = installerFailedNotice(e);
      if (c) out.push(c);
    }
  }
  return out;
}

let wired: (() => void) | null = null;

/** Shows every `store-notice` and the sign-in outcomes as desktop cards. Once per shell. */
export function initStoreCards(): () => void {
  if (wired) return wired;
  const offNotice = onStoreNotice((n: StoreNotice) => showCard(noticeCard(n), n.source));
  const offLogin = onStoreLogin((e, wasExpired) => {
    if (e.outcome === 'connected' && e.source === 'itch' && e.via === 'api_key' && itchKeySwitching) {
      itchKeySwitching = false;
      itchKeySwitchedCard();
    } else if (e.outcome === 'connected') showCard(connectedNotice(e.source, e.username, wasExpired), e.source);
    else if (e.outcome === 'failed' && e.source === 'itch') {
      // The browser step's errors have their own cards; a pasted key's are on the form.
      if (e.via === 'api_key') return;
      const card = itchSignInCard(itchSignInError(e.error, gameStores.status('itch')?.tool.state === 'failed', e.code ?? ''));
      if (card) showCard(card, 'itch');
    } else if (e.outcome === 'failed') showCard(loginFailedNotice(e.source, e.error), e.source);
  });
  let prev = new Map<number, DownloadEntry>(downloads.entries.map((e) => [e.id, e]));
  const offSnap = onSnapshot((entries, first) => {
    if (!first) for (const c of installerCards(prev, entries)) showCard(c);
    prev = new Map(entries.map((e) => [e.id, e]));
  });
  wired = () => {
    offNotice();
    offLogin();
    offSnap();
    wired = null;
  };
  return wired;
}
