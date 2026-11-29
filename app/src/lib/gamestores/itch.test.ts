// itch.io in the app (docs/stores-itch-plan.md; ItchStore README): the store
// is known everywhere (its source, mark, caps and tool) and shown since
// Phase 4, with its own words for the sign-in, the Build choice, Details and
// Downloads (`itch.ts`).
import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import type { DownloadEntry, StoreInstallOptions, StoreSource, StoreStatus } from '../api';
import { gameKey, parseGameKey, STORE_SOURCES } from '../gameKey';
import { STOREFRONT_ORDER } from '../romm/order';
import { rommStatus } from '../romm/fixtures.test-util';
import { enabledStatuses, settleBrowserWaits } from '../stores/gameStores.svelte';
import { welcomeRows as tvWelcomeRows } from '../tv/startup/welcomePage';
import { welcomeRows } from '../welcome';
import { status } from './fixtures.test-util';
import { executableHelp, storeButtons, storeDetailChips, storeFacts, storeLines } from './details';
import { storeEntryLine } from './downloads';
import { baseItchStatus, FakeStores, FAKE_ITCH_KEY } from './fakeApi';
import { initialChoice, installDialogView, installRequest } from './install';
import {
  ITCH_NO_SILENT_LINE,
  ITCH_SIGNIN_ERRORS,
  isItchNoSilent,
  itchAccountLine,
  itchBuildRows,
  itchBuildsInfo,
  itchDisconnectConfirm,
  itchHiddenChip,
  itchKeyError,
  itchLoginErrorOf,
  itchNotConnectedLede,
  itchNotShownLine,
  itchPill,
  itchRunsLine,
  itchSetupNote,
  itchSignedInWith,
  itchSignInCard,
  itchSignInError,
  itchSignInErrorLine,
  itchStartLabel,
  itchWaitToolLine,
  itchWizardCard,
} from './itch';
import {
  canBackup,
  canVerify,
  ENABLED_STORES,
  hasCloud,
  hasDlc,
  hasTool,
  isEnabledStore,
  managedByClient,
  noBackupReason,
  STORE_ORDER,
  storeMark,
  storeName,
  storeOfKey,
  storesLede,
  storeTool,
} from './marks';
import { storeRailGroups } from './rail';
import { accountLine, disconnectConfirm, notConnectedLede } from './settings';

const itch = (over: Partial<StoreStatus> = {}): StoreStatus => ({ ...baseItchStatus(), ...over });
const fake = () => new FakeStores();
const optionsOf = (id: string): StoreInstallOptions => fake().installOptions(fake().games.find((g) => g.key === `itch:${id}`) ?? null);

describe('itch.io as a store', () => {
  it('is a known store source', () => {
    expect(STORE_SOURCES).toContain('itch');
    expect(STORE_ORDER).toContain('itch');
    expect(STOREFRONT_ORDER).toContain('itch');
    expect(parseGameKey('itch:48')).toEqual({ source: 'itch', storeId: '48' });
    expect(gameKey({ source: 'itch', store_id: '48', rom_id: null })).toBe('itch:48');
    expect(storeOfKey('itch:48')).toBe('itch');
  });

  it('has its mark, tool and v1 caps: no cloud saves, backups, DLC or Verify', () => {
    expect(storeName('itch')).toBe('itch.io');
    expect(storeMark('itch')).toMatchObject({ mono: 'i', hue: 'hsl(0 75% 52%)' });
    expect(storeTool('itch')).toEqual({ name: 'butler', pkg: 'butler' });
    expect(hasTool('itch')).toBe(true);
    expect(hasCloud('itch')).toBe(false);
    expect(canBackup('itch')).toBe(false);
    expect(hasDlc('itch')).toBe(false);
    expect(canVerify('itch')).toBe(false);
    expect(managedByClient('itch')).toBe(false);
    expect(noBackupReason('itch')).toBe('itch.io games can’t be backed up yet.');
  });

  it('is enabled: a rail group between GOG and Steam, a welcome row and a lede sentence', () => {
    expect(ENABLED_STORES).toContain('itch');
    expect(isEnabledStore('itch')).toBe(true);
    const statuses = [status({ source: 'gog' }), itch()];
    expect(enabledStatuses(statuses).map((s) => s.source)).toEqual(['gog', 'itch']);
    expect(storeRailGroups(statuses).map((g) => g.source)).toEqual(['gog', 'itch']);
    expect(welcomeRows(rommStatus(), statuses).map((r) => r.id)).toEqual(['amazon', 'epic', 'gog', 'itch', 'romm', 'steam']);
    expect(welcomeRows(rommStatus(), [itch({ connection: 'not_connected', username: '' })]).find((r) => r.id === 'itch')).toMatchObject({
      kind: 'itch',
      sub: 'Sign in on itch.io in your browser, or use an API key.',
    });
    // TV mode lists it too until its own screens come (TVItchStore).
    const tv = tvWelcomeRows(rommStatus(), (s: StoreSource) => (s === 'itch' ? itch() : null), false);
    expect(tv.map((r) => r.id)).toEqual(['amazon', 'epic', 'gog', 'itch', 'romm', 'steam']);
    expect(storesLede()).toContain(' itch.io games install with butler, itch.io’s own open-source tool, which keeps its login the same way. Steam');
  });
});

describe('the browser wait (waiting_for_browser)', () => {
  it('reads as the state before it everywhere but the itch.io card', () => {
    const off = settleBrowserWaits([itch({ connection: 'waiting_for_browser', username: '' }), status({ source: 'gog' })]);
    expect(off.waiting).toEqual(['itch']);
    expect(off.statuses.map((s) => s.connection)).toEqual(['not_connected', 'connected']);
    const expired = settleBrowserWaits([itch({ connection: 'waiting_for_browser' })]);
    expect(expired.statuses[0].connection).toBe('expired');
    expect(settleBrowserWaits([itch()]).waiting).toEqual([]);
  });
});

describe('the itch.io card', () => {
  it('words its header and pill, Signing in… while the browser step runs', () => {
    expect(itchAccountLine(itch())).toBe('Signed in as sam-plays');
    expect(itchAccountLine(itch({ connection: 'not_connected', username: '', installed_count: 3 }))).toBe('Not signed in · 3 games installed here');
    expect(accountLine(itch({ connection: 'not_connected', username: '', installed_count: 0 }))).toBe('Not signed in');
    expect(itchPill(itch(), false)).toEqual({ text: 'Connected', tone: 'ok' });
    expect(itchPill(itch({ connection: 'expired' }), true).text).toBe('Login expired');
    expect(itchPill(itch({ connection: 'not_connected' }), true)).toEqual({ text: 'Signing in…', tone: 'busy' });
    expect(itchPill(itch({ connection: 'not_connected' }), false).text).toBe('Not connected');
  });

  it('words the not-connected lede with butler’s license and size', () => {
    const lede = 'Sign in to itch.io to see the games you own in the Library and install them. GRID installs with butler (itch.io’s own tool, MIT, 11 MB), which it downloads when you connect. Browser games (HTML5, Flash) and pages that aren’t games don’t show.';
    expect(itchNotConnectedLede(itch())).toBe(lede);
    expect(notConnectedLede(itch())).toBe(lede);
  });

  it('shows butler installing in the waiting box, then installed', () => {
    const t = baseItchStatus().tool;
    expect(itchWaitToolLine(itch({ tool: { ...t, state: 'installing', done: 4_293_878, total: 10_734_695 } }), true)).toEqual({
      text: 'Installing butler (11 MB) meanwhile · 40%',
      pct: 40,
    });
    expect(itchWaitToolLine(itch(), true)).toEqual({ text: 'butler 15.32.0 · installed', pct: null });
    expect(itchWaitToolLine(itch(), false)).toBeNull();
  });

  it('reads each sign-in error from the backend’s words', () => {
    expect(itchSignInError('itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key.')).toBe('port');
    expect(itchSignInError('You cancelled the itch.io sign-in.')).toBe('denied');
    expect(itchSignInError('The itch.io sign-in took too long. Try again.')).toBe('timeout');
    expect(itchSignInError('couldn’t reach itch.io')).toBe('net');
    expect(itchSignInError('butler stopped: no Internet connection')).toBe('net');
    expect(itchSignInError('the download didn’t match its checksum')).toBe('toolfail');
    expect(itchSignInError('anything', true)).toBe('toolfail');
    expect(itchSignInError('That itch.io sign-in didn’t come from GRID. Try again.')).toBe('other');
  });

  it('reads the backend’s code before its words', () => {
    expect(itchSignInError('whatever', false, 'port_busy')).toBe('port');
    expect(itchSignInError('whatever', false, 'denied')).toBe('denied');
    expect(itchSignInError('couldn’t reach itch.io', false, 'timed_out')).toBe('timeout');
    expect(itchSignInError('x', false, 'network')).toBe('net');
    expect(itchSignInError('x', false, 'butler_failed')).toBe('toolfail');
    // `other` shows the backend's words, even ones that sound like the network.
    expect(itchSignInError('couldn’t reach itch.io', false, 'other')).toBe('other');
    // An unknown or missing code falls back to the words.
    expect(itchSignInError('You cancelled the itch.io sign-in.', false, 'something_new')).toBe('denied');
    expect(itchKeyError('anything', 'key_network')).toBe('net');
    expect(itchKeyError('couldn’t reach itch.io', 'key_rejected')).toBe('bad');
    expect(itchKeyError('couldn’t reach itch.io', '')).toBe('net');
  });

  it('reads a refused command’s code and words', () => {
    expect(itchLoginErrorOf({ code: 'port_busy', message: 'port 41275' })).toEqual({ code: 'port_busy', message: 'port 41275' });
    expect(itchLoginErrorOf(Object.assign(new Error('invalid key'), { code: 'key_rejected' }))).toEqual({ code: 'key_rejected', message: 'invalid key' });
    expect(itchLoginErrorOf(new Error('plain'))).toEqual({ code: '', message: 'plain' });
    expect(itchLoginErrorOf('text')).toEqual({ code: '', message: 'text' });
  });

  it('words the card’s red line, the error card and the primary button', () => {
    expect(itchSignInErrorLine('denied', 'x')).toBe('You didn’t allow GRID on itch.io, so nothing changed. Try again, or sign in with an API key.');
    expect(itchSignInErrorLine('timeout', '')).toBe(ITCH_SIGNIN_ERRORS.timeout);
    expect(ITCH_SIGNIN_ERRORS.timeout).toContain('after 5 minutes');
    expect(itchSignInErrorLine('other', 'That itch.io sign-in didn’t come from GRID. Try again.')).toBe('That itch.io sign-in didn’t come from GRID. Try again.');
    expect(itchSignInCard('port')).toBeNull();
    expect(itchSignInCard('denied')).toEqual({ text: 'itch.io sign-in was denied', error: true, action: { kind: 'try_again' } });
    expect(itchSignInCard('timeout')?.text).toBe('Stopped waiting for itch.io sign-in');
    expect(itchSignInCard('net')?.text).toBe('Couldn’t sign in to itch.io');
    expect(itchSignInCard('toolfail')?.text).toBe('Couldn’t install butler');
    expect(itchStartLabel(null)).toBe('Sign in with itch.io');
    expect(itchStartLabel('port')).toBe('Sign in with itch.io');
    expect(itchStartLabel('denied')).toBe('Try again');
  });

  it('tells a refused key from the network', () => {
    expect(itchKeyError('invalid key')).toBe('bad');
    expect(itchKeyError('couldn’t reach itch.io')).toBe('net');
  });

  it('words the connected rows: Signed in with, Not shown, and the 4 not shown chip', () => {
    expect(itchSignedInWith(itch())).toBe('itch.io in your browser · butler keeps the login in GRID’s data folder');
    expect(itchSignedInWith(itch({ itch: { signed_in_with: 'api_key', hidden: { browser: 0, macos_only: 0, not_game: 0 } } }))).toBe(
      'An API key · butler keeps the login in GRID’s data folder',
    );
    expect(itchSignedInWith(itch({ itch: null }))).toBeNull();
    expect(itchNotShownLine(itch())).toBe(
      '2 browser games (HTML5 or Flash), 1 macOS-only game, 1 page that isn’t a game. GRID lists only games it can install.',
    );
    expect(itchNotShownLine(itch({ itch: null }))).toBeNull();
    expect(itchHiddenChip(itch())).toEqual({
      text: '4 not shown',
      title: 'Browser games (HTML5, Flash), macOS-only games and pages that aren’t games don’t show. Settings › Game stores lists them.',
    });
    expect(itchHiddenChip(itch({ itch: { signed_in_with: 'browser', hidden: { browser: 0, macos_only: 0, not_game: 0 } } }))).toBeNull();
  });

  it('words the Disconnect confirm', () => {
    const c = itchDisconnectConfirm(itch());
    expect(c.bold).toBe('Disconnect itch.io?');
    expect(c.rest).toBe(
      'GRID signs butler out of itch.io and deletes butler and its files, your itch.io login with them, from this computer. The 3 installed games stay and still play; they can’t install or update until you connect again.',
    );
    expect(disconnectConfirm(itch())).toEqual(c);
  });
});

describe('the install dialog’s Build', () => {
  it('lists Paper Fox Run’s three builds, the Linux build recommended', () => {
    const opts = optionsOf('48104');
    expect(itchBuildRows(opts)).toEqual([
      { id: '710401', title: 'Linux build · runs natively', file: 'paper-fox-run-linux.zip', meta: ' · v1.2 · 180 MB', recommended: true, platform: 'linux' },
      { id: '710402', title: 'Linux build (32-bit) · runs natively', file: 'paper-fox-run-linux-32bit.zip', meta: ' · v1.2 · 170 MB', recommended: false, platform: 'linux' },
      { id: '710403', title: 'Windows build · runs with Proton', file: 'PaperFoxRun-win64.zip', meta: ' · v1.2 · 200 MB', recommended: false, platform: 'windows' },
    ]);
  });

  it('marks a setup program and sends the chosen upload', () => {
    const opts = optionsOf('48107');
    const rows = itchBuildRows(opts);
    expect(rows[1].meta).toContain('· setup program');
    const g = fake().games.find((x) => x.key === 'itch:48107')!;
    const choice = initialChoice(opts);
    expect(choice.uploadId).toBe('710701');
    expect(installDialogView(g, 'itch.io', opts, choice)).toMatchObject({ showCompat: false, versions: [] });
    const win = { ...choice, uploadId: '710702', platform: 'windows' as const };
    expect(installDialogView(g, 'itch.io', opts, win)).toMatchObject({ showCompat: true, sub: 'itch.io · 330 MB download' });
    expect(installRequest(g, win)).toMatchObject({ upload_id: '710702', platform: 'windows', compat_tool: 'GE-Proton10-17' });
    expect(itchSetupNote('GE-Proton10-17')).toBe(
      'This build is a setup program. GRID downloads it, then runs it silently under GE-Proton10-17 and adds the game when it finishes. If it can’t run silently, its setup window opens: finish it there and GRID adds the game when it closes.',
    );
  });

  it('shows a single build in one box (Glasswing)', () => {
    expect(itchBuildRows(optionsOf('48105'))).toHaveLength(1);
  });
});

describe('Details for an itch.io game', () => {
  const games = () => fake().gamesOf('itch');
  const ctx = (key: string) => {
    const game = games().find((g) => g.key === key)!;
    return { game, status: itch(), job: null, playing: false, confirm: null } as const;
  };
  const opts = { nowSeconds: 1000, lastPlayedAt: 0, compat: 'GE-Proton10-17', onDrives: [], syncing: false };

  it('has no Verify and repair and no Backup to drive', () => {
    const labels = storeButtons(ctx('itch:48101')).map((b) => b.label);
    expect(labels).toEqual(['Play', 'Game Settings', 'Uninstall']);
    expect(storeButtons(ctx('itch:48103')).map((b) => b.label)).toContain('Update to 1.1');
  });

  it('words the build lines, the setup program and why it can’t be backed up', () => {
    const tin = storeLines(ctx('itch:48102'), opts).map((l) => l.text);
    expect(tin).toEqual(['Never played', 'Windows build · runs with Proton', 'Installed with its setup program', 'itch.io games can’t be backed up yet.']);
    expect(storeLines(ctx('itch:48101'), opts).map((l) => l.text)[1]).toBe('Runs natively · Linux build');
    const paper = storeLines(ctx('itch:48104'), { ...opts, itchBuilds: itchBuildsInfo(optionsOf('48104')) }).map((l) => l.text);
    expect(paper).toContain('Linux build · runs natively · 3 builds to choose from');
    expect(itchRunsLine(ctx('itch:48105').game, itchBuildsInfo(optionsOf('48105')))).toBe('Windows build · runs with Proton');
  });

  it('chips Linux build / Windows build and adds the Build fact', () => {
    expect(storeDetailChips(ctx('itch:48101').game, false).map((c) => c.text)).toEqual(['itch.io', 'v1.4.2', 'Linux build']);
    expect(storeDetailChips(ctx('itch:48102').game, false).map((c) => c.text)).toContain('Windows build');
    expect(storeFacts(ctx('itch:48102').game).at(-1)).toEqual({ term: 'Build', value: 'TinMoonDiner-Setup-0.9.exe', code: true });
    expect(storeFacts(ctx('itch:48104').game, 'paper-fox-run-linux.zip').at(-1)).toEqual({ term: 'Build', value: 'paper-fox-run-linux.zip', code: true });
  });

  it('words Game Settings’ executable help', () => {
    expect(executableHelp('itch', ctx('itch:48101').game)).toBe('Picked by butler from the game’s files. Picking another one makes it your choice; updates won’t change it.');
    expect(executableHelp('itch', ctx('itch:48102').game)).toBe(
      'Found by GRID after the setup program ran. Picking another one makes it your choice; updates won’t change it.',
    );
  });
});

describe('Downloads for itch.io', () => {
  const row = (over: Partial<DownloadEntry>): DownloadEntry =>
    ({
      id: 1, job: 'store', kind: 'store_install', rom_id: 0, title: 'Saltmarsh Radio', source_id: 'itch:48106', platform: 'itch.io', status: 'installing',
      downloaded_bytes: 0, total_bytes: 0, speed_bps: 0, install_processed_bytes: 3, install_total_bytes: 10, error: '', detail: '',
      drive_id: '', drive_name: '', drive_label: '', batch: 0, phase: 'installer_silent', failure: null, ...over,
    }) as DownloadEntry;

  it('runs a setup program silently, waits for its window, then says it ran', () => {
    expect(storeEntryLine(row({}))).toBe('Running the setup program silently · 30%');
    expect(storeEntryLine(row({ phase: 'installer_wizard' }))).toBe('Waiting for the installer’s setup window · finish it there');
    expect(storeEntryLine(row({ status: 'completed' }))).toBe('Installed · ran its setup program');
    expect(storeEntryLine(row({ status: 'completed', phase: 'installing', install_total_bytes: 1024 ** 3 }))).toBe('Installed · 1.0 GB');
    expect(itchWizardCard('Saltmarsh Radio').text).toBe(
      'The Saltmarsh Radio setup program couldn’t run silently, so its setup window opened. Finish it there; GRID adds the game when it closes.',
    );
  });

  it('a setup program with no silent mode that failed in TV mode reads the same on the desktop', () => {
    const failure = { code: 'installer_silent_failed' as const, base_title: '', base_gog_id: '', kept: true, reason: 'its setup program has no silent mode', reason_code: 'no_silent_mode' as const };
    const failed = row({ status: 'failed', failure });
    expect(isItchNoSilent(failed)).toBe(true);
    expect(storeEntryLine(failed)).toBe(ITCH_NO_SILENT_LINE);
    // By its code, not its words; the words only without a code.
    expect(isItchNoSilent(row({ status: 'failed', failure: { ...failure, reason: '' } }))).toBe(true);
    expect(isItchNoSilent(row({ status: 'failed', failure: { ...failure, reason_code: 'damaged' } }))).toBe(false);
    expect(isItchNoSilent(row({ status: 'failed', failure: { ...failure, reason_code: undefined } }))).toBe(true);
    // Another silent failure keeps the shared failed line.
    const disk = row({ status: 'failed', error: 'x', failure: { ...failure, reason: 'there isn’t enough disk space', reason_code: 'disk_full' } });
    expect(storeEntryLine(disk)).not.toBe(ITCH_NO_SILENT_LINE);
    expect(storeEntryLine(disk).startsWith('Failed · ')).toBe(true);
  });
});

describe('the fake itch.io sign-in', () => {
  it('waits for the browser, then connects (the dev mock’s finish in the browser)', () => {
    const f = fake();
    const events: { event: string; payload: unknown }[] = [];
    f.emit = (event, payload) => events.push({ event, payload });
    f.scenario('notConnected', 'itch');
    f.handle('itch_open_login_browser', {});
    expect(f.statuses.itch.connection).toBe('waiting_for_browser');
    expect(f.entries.some((e) => e.kind === 'store_tool' && e.source_id === 'itch')).toBe(true);
    f.itchFinish();
    expect(f.statuses.itch.connection).toBe('connected');
    expect(f.statuses.itch.tool.state).toBe('installed');
    expect(events.some((e) => e.event === 'store-login' && (e.payload as { outcome: string }).outcome === 'connected')).toBe(true);
  });

  it('refuses at once when port 41275 is busy, and fails a key itch.io refuses', async () => {
    const f = fake();
    f.itchKeyDelayMs = 0;
    f.scenario('notConnected', 'itch');
    f.nextItchLogin = 'port';
    expect(() => f.handle('itch_open_login_browser', {})).toThrow(/port 41275/);
    expect(() => f.handle('itch_open_login_browser', {})).toThrow(expect.objectContaining({ code: 'port_busy' }));
    f.nextItchKey = 'bad';
    const events: { event: string; payload: unknown }[] = [];
    f.emit = (event, payload) => events.push({ event, payload });
    await expect(f.handle('itch_login_api_key', { key: FAKE_ITCH_KEY }) as Promise<unknown>).rejects.toThrow('invalid key');
    // A refused key's store-login says it was the key, as the backend's does.
    expect(events.find((e) => e.event === 'store-login')?.payload).toMatchObject({ outcome: 'failed', code: 'key_rejected', via: 'api_key' });
    f.nextItchKey = 'ok';
    await f.handle('itch_login_api_key', { key: FAKE_ITCH_KEY });
    expect(f.statuses.itch.itch?.signed_in_with).toBe('api_key');
  });
});
