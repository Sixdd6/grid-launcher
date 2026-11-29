import { existsSync } from 'node:fs';
import path from 'node:path';
import { dataDir, TRANSITION_TIMEOUT } from '../helpers/env.js';
import {
  butlerDir,
  closeWithEscape,
  compatRuns,
  confirmInstall,
  coverTags,
  detailsLine,
  disconnectItch,
  FAKE_STORE_TOKEN,
  gameRuns,
  invoke,
  ITCH,
  itchCard,
  LOGIN_TIMEOUT,
  openDownloads,
  openInstallDialog,
  openItch,
  openItchCard,
  openItchDetails,
  signInWithKey,
  startApp,
  testId,
  waitForDownloadLine,
  waitItchTitles,
  waitPill,
  waitText,
} from '../helpers/itch.js';
import { waitForToast } from '../helpers/toasts.js';

/** The longest an install of a fake upload takes (five 150 ms steps, a setup run of two seconds). */
const ITCH_INSTALL_TIMEOUT = 30_000;

const itchDir = () => path.join(dataDir(), 'library', 'itch.io');

/** Waits until Lantern Drift's cover carries UPDATE. */
async function waitUpdateTag(title: string): Promise<void> {
  await openItch('installed');
  const { badge } = await itchCard(title);
  await browser.waitUntil(async () => (await coverTags(badge)).includes('UPDATE'), {
    timeout: LOGIN_TIMEOUT,
    timeoutMsg: `${title} never carried UPDATE`,
  });
}

/** Details › Update to 1.3.0 on Lantern Drift, then waits for the update to finish. */
async function updateLantern(): Promise<void> {
  await openItchDetails('Lantern Drift');
  await waitText('store-details-update', 'Update to 1.3.0');
  await $(testId('store-details-update')).click();
  await waitForToast('Update for Lantern Drift added to download queue');
  await closeWithEscape('store-details');
  await waitForToast('Lantern Drift updated', { timeout: ITCH_INSTALL_TIMEOUT });
  await openDownloads();
  await waitForDownloadLine(/^Updated to 1\.3\.0/, ITCH_INSTALL_TIMEOUT);
  await openItch('installed');
  await openItchDetails('Lantern Drift');
  await waitText('store-details-chip-version', 'v1.3.0');
  await expect($(testId('store-details-update'))).not.toExist();
  await closeWithEscape('store-details');
}

/** Installs Lantern Drift's Linux build (the dialog's default). */
async function installLantern(): Promise<void> {
  await openInstallDialog('Lantern Drift');
  await confirmInstall();
  await waitForToast('Lantern Drift added to download queue');
  await waitForToast('Lantern Drift installed', { timeout: ITCH_INSTALL_TIMEOUT });
}

/**
 * Stage `itch-library` (ItchStore README, "Library", "Install dialog",
 * "Downloads", "Details for an itch.io game"): signed in with a key, the
 * owned list (no HTML5 game or soundtrack, a game with two keys once, the
 * "2 not shown" chip), installs of a Linux build (Play runs the fake
 * `.x86_64`), a Windows-only zip (Proton: the row runs through umu-run in
 * its prefix) and a setup program (its window "runs" through umu-run and
 * the game it installed is found), an update to 1.3.0, uninstall, and after
 * Disconnect and a new sign-in an update that still works (butler's caves
 * rebuilt from the install folders' receipts, `Install.Locations.Scan`).
 */
describe('itch-library', () => {
  before(async () => {
    await startApp();
    await openItchCard();
    await signInWithKey(FAKE_STORE_TOKEN);
    await waitPill('Connected');
    await waitText('store-card-owned-itch', /^4 · 0 installed · updated /, LOGIN_TIMEOUT);
  });

  it('lists the owned games: no browser game or soundtrack, a second key once, “2 not shown”', async () => {
    await openItch('available');
    await waitText('library-title', 'itch.io · Available');
    await waitItchTitles(ITCH.shown);
    await expect($(testId('library-rail-count-store-itch-available'))).toHaveText('4');
    await expect($(testId('store-chip-account'))).toHaveText(`Signed in as ${ITCH.account}`);
    await waitText('store-chip-hidden', '2 not shown');
    await expect($(testId('library-store-refresh'))).toHaveText('Refresh');
    await expect($(testId('library-store-installer'))).not.toExist();
    await expect($(testId('store-chip-cloud'))).not.toExist();
  });

  it('a game not installed reads its default build and the number of builds in Details', async () => {
    await openItchDetails('Lantern Drift');
    await waitText('store-details-runs', /runs natively · 2 builds to choose from$/);
    await expect($(testId('store-details-verify'))).not.toExist();
    await expect($(testId('store-details-backup'))).not.toExist();
    expect(await detailsLine('store-details-no-backup')).toBe('itch.io games can’t be backed up yet.');
    await closeWithEscape('store-details');
  });

  it('installs a Linux build: two Build radios, the Linux one recommended, a Downloads row, then installed', async () => {
    await openInstallDialog('Lantern Drift');
    const linux = $(testId('store-install-build-81001'));
    const windows = $(testId('store-install-build-81002'));
    await expect(linux).toHaveText(expect.stringContaining('runs natively'));
    await expect(linux).toHaveText(expect.stringContaining('lantern-drift-linux.zip'));
    await expect(linux).toHaveText(expect.stringContaining('Recommended'));
    await expect(linux.$('input')).toBeSelected();
    await expect(windows).toHaveText(expect.stringContaining('Windows build · runs with Proton'));
    await expect(windows).not.toHaveText(expect.stringContaining('Recommended'));
    await expect($(testId('store-install-dialog'))).toHaveText(
      expect.stringContaining('Soundtracks, art books and other files that aren’t the game aren’t listed.'),
    );
    await expect($(testId('store-install-setup-note'))).not.toExist();
    await confirmInstall();
    await waitForToast('Lantern Drift added to download queue');
    await openDownloads();
    await waitForDownloadLine(/^Installed · /, ITCH_INSTALL_TIMEOUT);
    await waitForToast('Lantern Drift installed', { timeout: ITCH_INSTALL_TIMEOUT });
    expect(existsSync(path.join(itchDir(), 'lantern-drift', 'lantern-drift.x86_64'))).toBe(true);
  });

  it('Details of the installed Linux build, and Play runs the game natively', async () => {
    await openItch('installed');
    await openItchDetails('Lantern Drift');
    await waitText('store-details-runs', 'Runs natively · Linux build');
    await expect($(testId('store-details-chip-store'))).toHaveText('itch.io');
    await expect($(testId('store-details-chip-platform'))).toHaveText('Linux build');
    await expect($(testId('store-details-chip-version'))).toHaveText('v1.2.0');
    await expect($(testId('store-details-setup-ran'))).not.toExist();
    const before = gameRuns().length;
    await $(testId('store-details-play')).click();
    await browser.waitUntil(async () => gameRuns().length > before, {
      timeout: LOGIN_TIMEOUT,
      timeoutMsg: 'the fake Linux game never ran',
    });
    expect(gameRuns()[before]).toMatch(/\/lantern-drift\/lantern-drift\.x86_64 ?$/);
    await waitText('store-details-chip-playing', 'Playing');
    // It runs natively: no umu-run or wine.
    expect(compatRuns().some((r) => r.argv[0]?.includes('lantern-drift'))).toBe(false);
    await $(testId('store-details-chip-playing')).waitForExist({ reverse: true, timeout: 15_000 });
    await closeWithEscape('store-details');
  });

  it('installs a Windows-only zip on Linux: one build “runs with Proton”, the compatibility tool, then Play through umu-run', async () => {
    await openInstallDialog('Moss Courier');
    await expect($(testId('store-install-build-one'))).toHaveText(expect.stringContaining('Windows build · runs with Proton'));
    await expect($(testId('store-install-build-one'))).toHaveText(expect.stringContaining('moss-courier-win64.zip'));
    await expect($(testId('store-install-compat'))).toHaveValue('GE-Proton9-20');
    await expect($(testId('store-install-setup-note'))).not.toExist();
    await confirmInstall();
    await waitForToast('Moss Courier installed', { timeout: ITCH_INSTALL_TIMEOUT });

    await openItch('installed');
    await openItchDetails('Moss Courier');
    await waitText('store-details-runs', 'Windows build · runs with Proton');
    await expect($(testId('store-details-chip-platform'))).toHaveText('Windows build');
    const before = compatRuns().length;
    await $(testId('store-details-play')).click();
    await browser.waitUntil(async () => compatRuns().length > before, {
      timeout: LOGIN_TIMEOUT,
      timeoutMsg: 'Moss Courier never ran through the compatibility tool',
    });
    const folder = path.join(itchDir(), 'moss-courier');
    const run = compatRuns()[before];
    expect(run.argv[0]).toBe(path.join(folder, 'MossCourier.exe'));
    expect(run.env).toContain('PROTONPATH=GE-Proton9-20');
    expect(run.env.find((l) => l.startsWith('WINEPREFIX='))).toBe(`WINEPREFIX=${path.join(folder, 'prefix')}`);
    await $(testId('store-details-chip-playing')).waitForExist({ reverse: true, timeout: 15_000 });
    await closeWithEscape('store-details');
  });

  it('installs a setup program: the note, its window runs under Proton, the game it installed is found', async () => {
    await openInstallDialog('Brine Keeper');
    await expect($(testId('store-install-build-one'))).toHaveText(expect.stringContaining('BrineKeeperSetup.exe'));
    await expect($(testId('store-install-build-one'))).toHaveText(expect.stringContaining('setup program'));
    await waitText('store-install-setup-note', /^This build is a setup program\. GRID downloads it, then runs it silently under GE-Proton9-20/);
    await confirmInstall();
    await waitForToast('Brine Keeper added to download queue');
    // GRID can't name the setup program (no NSIS or Inno mark), so it has no
    // silent run: its window opens at once (desktop mode), with a card.
    await waitForToast(
      'The Brine Keeper setup program couldn’t run silently, so its setup window opened. Finish it there; GRID adds the game when it closes.',
      { timeout: ITCH_INSTALL_TIMEOUT },
    );
    await waitForToast('Brine Keeper installed', { timeout: ITCH_INSTALL_TIMEOUT });
    await openDownloads();
    await waitForDownloadLine(/^Installed · ran its setup program$/, ITCH_INSTALL_TIMEOUT);

    const folder = path.join(itchDir(), 'brine-keeper');
    const setupRun = compatRuns().find((r) => r.argv[0] === path.join(folder, 'BrineKeeperSetup.exe'));
    expect(setupRun).toBeDefined();
    // Only its window: no silent flags.
    expect(setupRun!.argv.slice(1)).toEqual([]);
    expect(setupRun!.env).toContain('PROTONPATH=GE-Proton9-20');
    expect(setupRun!.env).toContain(`WINEPREFIX=${path.join(folder, 'game', 'prefix')}`);
    // The setup file is gone once it installed; the game stays.
    expect(existsSync(path.join(folder, 'BrineKeeperSetup.exe'))).toBe(false);
    expect(existsSync(path.join(folder, 'game', 'BrineKeeper.exe'))).toBe(true);

    await openItch('installed');
    await openItchDetails('Brine Keeper');
    await waitText('store-details-setup-ran', 'Installed with its setup program');
    await waitText('store-details-runs', 'Windows build · runs with Proton');
    const before = compatRuns().length;
    await $(testId('store-details-play')).click();
    await browser.waitUntil(async () => compatRuns().length > before, {
      timeout: LOGIN_TIMEOUT,
      timeoutMsg: 'Brine Keeper never ran',
    });
    expect(compatRuns()[before].argv[0]).toBe(path.join(folder, 'game', 'BrineKeeper.exe'));
    await $(testId('store-details-chip-playing')).waitForExist({ reverse: true, timeout: 15_000 });
    await closeWithEscape('store-details');
  });

  it('updates Lantern Drift to 1.3.0 when butler has a new build', async () => {
    // The check GRID runs at start and after a sign-in, run now.
    await invoke('store_check_updates', { source: 'itch' });
    await waitForToast('Lantern Drift: update 1.3.0 is available', { timeout: LOGIN_TIMEOUT });
    await waitUpdateTag('Lantern Drift');
    await updateLantern();
  });

  it('uninstalls Lantern Drift with two clicks; it goes back to Available', async () => {
    await openItch('installed');
    await openItchDetails('Lantern Drift');
    await $(testId('store-details-uninstall')).click();
    await expect($(testId('store-details-uninstall-confirm'))).toHaveText('Confirm uninstall');
    await $(testId('store-details-uninstall-confirm')).click();
    await waitForToast(/^Lantern Drift uninstalled$/, { timeout: LOGIN_TIMEOUT });
    await $(testId('store-details'))
      .waitForExist({ reverse: true, timeout: TRANSITION_TIMEOUT })
      .catch(() => browser.keys('Escape'));
    await browser.waitUntil(async () => !existsSync(path.join(itchDir(), 'lantern-drift')), {
      timeout: LOGIN_TIMEOUT,
      timeoutMsg: 'Lantern Drift’s folder stayed after uninstall',
    });
    await openItch('available');
    await waitItchTitles(['Lantern Drift', 'Tin Lighthouse']);
  });

  it('after Disconnect and a new sign-in, an update still works (butler finds the installs again)', async () => {
    await installLantern();
    await openItchCard();
    await disconnectItch();
    expect(existsSync(butlerDir())).toBe(false);
    await expect($(testId('store-card-account-itch'))).toHaveText('Not signed in · 3 games installed here');
    // The games stay, with their folders.
    expect(existsSync(path.join(itchDir(), 'lantern-drift', '.itch', 'receipt.json.gz'))).toBe(true);

    await signInWithKey(FAKE_STORE_TOKEN);
    await waitPill('Connected');
    await waitText('store-card-owned-itch', /^4 · 3 installed · updated /, LOGIN_TIMEOUT);
    // The update check after the sign-in needs butler's caves back.
    await waitUpdateTag('Lantern Drift');
    await updateLantern();
    expect(existsSync(path.join(itchDir(), 'lantern-drift', 'lantern-drift.x86_64'))).toBe(true);
  });
});
