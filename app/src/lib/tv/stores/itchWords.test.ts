// itch.io in TV mode (TVItchStore README; prototype `tvitch.js`): the itch.io
// page, the waiting page, the API key page, the Build choice, the game page
// and Downloads, in the prototype's words.
import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import type { StoreInstallOptions, StoreStatus } from '../../api';
import { baseItchStatus } from '../../gamestores/fakeApi';
import { row, storeGame } from '../../gamestores/fixtures.test-util';
import {
  isItchNoSilent,
  itchBuildChoices,
  itchBuildFact,
  itchDeleteSetupWords,
  itchDisconnectBox,
  itchFailCard,
  itchKeyMain,
  itchKeyNote,
  itchKeyShown,
  itchMainLabel,
  itchNoSilentCard,
  itchPageRows,
  itchPageSub,
  itchRunLines,
  itchSetupNoteTv,
  itchTvErrorLine,
  ITCH_NO_SILENT_LINE,
  ITCH_NO_SILENT_SUB,
} from './itchWords';
import { deleteInstallerWords, deletesInstaller, tvChips, tvFacts, tvLeftLines, tvStoreActions, tvStoreButtons, tvStoreLine, tvStoreListSub } from './storeWords';

const st = (over: Partial<StoreStatus> = {}): StoreStatus => ({ ...baseItchStatus(), ...over });
const off = () => st({ connection: 'not_connected', username: '', installed_count: 0, itch: null, tool: { ...baseItchStatus().tool, state: 'not_installed', version: '' } });
const rows = (s: StoreStatus, error: Parameters<typeof itchPageRows>[1]['error'] = null, msg = '') => itchPageRows(s, { error, errorMessage: msg, owned: '7 · 3 installed · updated 5 min ago' });
const keys = (s: StoreStatus) => rows(s).map((r) => r.key);

describe('the itch.io page (TVItchStore § Settings › Game stores › itch.io)', () => {
  it('not connected: the lede, Use an API key instead, Store tool, License; Sign in with itch.io (Start)', () => {
    const r = rows(off());
    expect(r.map((x) => x.key)).toEqual(['lede', 'usekey', 'tool-off', 'license']);
    expect(r[0]).toMatchObject({ kind: 'note', text: expect.stringContaining('Sign in to itch.io to see the games you own') });
    expect(r[1]).toMatchObject({ label: 'Use an API key instead', sub: 'Make a key on itch.io on any device, then type it here with the on-screen keyboard', act: 'key' });
    expect(r[2]).toMatchObject({ label: 'Store tool', value: 'Installs when you connect · 11 MB' });
    expect(r[3]).toMatchObject({ label: 'License', sub: 'github.com/itchio/butler', value: 'butler · MIT' });
    expect(itchMainLabel(off(), null)).toBe('Sign in with itch.io');
    expect(itchPageSub(off())).toEqual({ text: 'Not signed in', bold: '' });
    expect(itchPageSub(st({ connection: 'not_connected', installed_count: 3 })).text).toBe('Not signed in · 3 games installed here');
  });

  it('while butler installs, the tool row says so', () => {
    const s = off();
    s.tool.state = 'installing';
    expect(rows(s).find((x) => x.key === 'tool-off')).toMatchObject({ value: 'Installing butler…' });
  });

  it('errors: a warning note in TV words; Try again except after port busy', () => {
    const lines = {
      port: 'itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key.',
      denied: 'You didn’t allow GRID on itch.io, so nothing changed. Try again, or sign in with an API key.',
      timeout: 'GRID stopped waiting after 5 minutes without hearing from the browser. Try again, or sign in with an API key.',
      net: 'Couldn’t finish signing in: GRID couldn’t reach itch.io. Check the connection and try again.',
      toolfail: 'Couldn’t install butler, which itch.io sign-in needs: the download didn’t match its checksum, so GRID deleted it. Try again.',
    } as const;
    for (const [k, text] of Object.entries(lines) as [keyof typeof lines, string][]) {
      expect(rows(off(), k).find((x) => x.key === 'error')).toEqual({ kind: 'note', key: 'error', text, warn: true });
      expect(itchMainLabel(off(), k)).toBe(k === 'port' ? 'Sign in with itch.io' : 'Try again');
    }
    expect(itchTvErrorLine('other', 'Couldn’t sign in to itch.io: something odd')).toBe('Couldn’t sign in to itch.io: something odd');
  });

  it('connected: Account, Signed in with, Games you own, Not shown, Store tool, License, folder, Library, Refresh, Disconnect; no main button', () => {
    const r = rows(st());
    // A browser sign-in also offers Use an API key (collections need one).
    expect(r.map((x) => x.key)).toEqual(['account', 'via', 'switchkey', 'owned', 'hidden', 'tool', 'license', 'folder', 'library', 'refresh', 'disconnect']);
    expect(r[1]).toMatchObject({ label: 'Signed in with', sub: 'butler keeps the login in GRID’s data folder', value: 'itch.io in the browser' });
    expect(r[2]).toMatchObject({ kind: 'row', label: 'Use an API key', sub: 'Collections need an API key. Your games and installs stay as they are.', act: 'key' });
    r.splice(2, 1);
    expect(r[3]).toMatchObject({
      label: 'Not shown',
      value: '4',
      sub: '2 browser games (HTML5 or Flash), 1 macOS-only game, 1 page that isn’t a game. GRID lists only games it can install.',
    });
    expect(r[4]).toMatchObject({ kind: 'info', value: 'butler 15.32.0 · installed' });
    expect(r[6]).toMatchObject({ label: 'Install folder', sub: 'New itch.io installs go here' });
    expect(r[9]).toMatchObject({ label: 'Disconnect…', danger: true });
    expect(rows(st({ itch: { signed_in_with: 'api_key', hidden: { browser: 0, macos_only: 0, not_game: 0 } } })).map((x) => x.key)).not.toContain('hidden');
    expect(rows(st({ itch: { signed_in_with: 'api_key', hidden: { browser: 0, macos_only: 0, not_game: 0 } } })).map((x) => x.key)).not.toContain('switchkey');
    expect(rows(st({ itch: { signed_in_with: 'api_key', hidden: { browser: 0, macos_only: 0, not_game: 0 } } }))[1]).toMatchObject({ value: 'An API key' });
    expect(itchMainLabel(st(), null)).toBeNull();
    expect(itchPageSub(st())).toEqual({ text: 'Signed in as ', bold: 'sam-plays' });
  });

  it('butler missing or failed: the Install / Try again row', () => {
    const missing = st({ tool: { ...baseItchStatus().tool, state: 'not_installed' } });
    expect(rows(missing).find((x) => x.key === 'tool')).toMatchObject({ kind: 'row', label: 'Store tool', sub: 'Not installed · 11 MB', value: 'Install', warn: true, act: 'tool' });
    const failed = st({ tool: { ...baseItchStatus().tool, state: 'failed' } });
    expect(rows(failed).find((x) => x.key === 'tool')).toMatchObject({ label: 'Couldn’t install butler', sub: 'The download didn’t match its checksum, so GRID deleted it', value: 'Try again' });
  });

  it('login expired: the warning, the sign-in rows, then the connected rows; Sign in with itch.io', () => {
    const s = st({ connection: 'expired' });
    expect(keys(s)).toEqual(['expired', 'usekey', 'tool-off', 'license', 'account', 'via', 'owned', 'hidden', 'folder', 'refresh', 'disconnect']);
    expect(rows(s)[0]).toMatchObject({ warn: true, text: 'Your itch.io login expired. Sign in again to see new games, install and update. Installed games still play.' });
    expect(itchMainLabel(s, null)).toBe('Sign in with itch.io');
  });

  it('Disconnect asks in ItchStore’s words', () => {
    expect(itchDisconnectBox(st())).toEqual({
      title: 'Disconnect itch.io?',
      body: 'GRID signs butler out of itch.io and deletes butler and its files, your itch.io login with them, from this computer. The 3 installed games stay and still play; they can’t install or update until you connect again.',
      ok: 'Disconnect',
    });
  });
});

describe('cards (TVItchStore § Inventory › Cards)', () => {
  it('a failed browser sign-in raises its error card; port busy has its own', () => {
    expect(itchFailCard('denied', '')).toEqual({ text: 'itch.io sign-in was denied', sub: 'GRID wasn’t allowed on itch.io.', error: true });
    expect(itchFailCard('timeout', '')).toEqual({ text: 'Stopped waiting for itch.io sign-in', sub: 'Nothing came back from the browser in 5 minutes.', error: true });
    expect(itchFailCard('net', '')).toEqual({ text: 'Couldn’t sign in to itch.io', sub: 'itch.io didn’t answer.', error: true });
    expect(itchFailCard('toolfail', '')).toEqual({ text: 'Couldn’t install butler', sub: 'Its download didn’t match its checksum.', error: true });
    expect(itchFailCard('port', '')).toBeNull();
  });
});

describe('the API key page (TVItchStore § itch.io API key)', () => {
  it('the masked key shows its last four characters; Not set while empty', () => {
    expect(itchKeyShown('', 0)).toBe('Not set');
    expect(itchKeyShown('real', 30)).toBe('••••••••real');
  });

  it('Connect is disabled while empty or checking, with the reason', () => {
    expect(itchKeyMain(false, false)).toEqual({ label: 'Connect', disabled: true, why: 'Enter your API key first.' });
    expect(itchKeyMain(true, true)).toEqual({ label: 'Connecting…', disabled: true, why: 'GRID is checking the key with itch.io.' });
    expect(itchKeyMain(false, true)).toEqual({ label: 'Connect', disabled: false });
  });

  it('the note: checking, not accepted, no network', () => {
    expect(itchKeyNote(true, null)).toEqual({ text: 'Checking the key with itch.io…', warn: false });
    expect(itchKeyNote(false, 'bad')).toEqual({ text: 'itch.io didn’t accept that key. Check that you entered all of it, or make a new one.', warn: true });
    expect(itchKeyNote(false, 'net')).toEqual({ text: 'Couldn’t reach itch.io. Check the connection and try again.', warn: true });
    expect(itchKeyNote(false, null)).toBeNull();
  });
});

const GB = 1024 ** 3;
const opts = (versions: StoreInstallOptions['versions']): StoreInstallOptions =>
  ({ versions, languages: [], default_language: '', dlc: [], install_dir: '/g', compat_tool: 'GE-Proton9-20', free_bytes: 400 * GB, volume: '/home' }) as unknown as StoreInstallOptions;

describe('the install page: Build (TVItchStore § Install page)', () => {
  const hollow = opts([
    { platform: 'linux', recommended: true, download_bytes: 0.31 * GB, disk_bytes: 0, upload_id: 'a', file_name: 'hollow-bell-linux.zip', version: '3.1' },
    { platform: 'windows', recommended: false, download_bytes: 0.33 * GB, disk_bytes: 0, upload_id: 'b', file_name: 'HollowBell-Setup.exe', version: '3.1', setup: true, note: 'Windows build · runs with Proton' },
  ]);

  it('one radio per build, the recommended one marked', () => {
    expect(itchBuildChoices(hollow, 'a')).toEqual([
      { kind: 'radio', id: 'a', label: 'Linux build · runs natively', recommended: true, sub: 'hollow-bell-linux.zip · v3.1 · 310 MB', on: true },
      { kind: 'radio', id: 'b', label: 'Windows build · runs with Proton', recommended: false, sub: 'HollowBell-Setup.exe · v3.1 · 330 MB · setup program', on: false },
    ]);
  });

  it('one build: an info row, its size as the value', () => {
    const one = opts([{ platform: 'windows', recommended: true, download_bytes: 0.7 * GB, disk_bytes: 0, upload_id: 'c', file_name: 'SaltmarshRadio_Setup.exe', version: '1.3', setup: true, note: 'Windows build · runs with Proton' }]);
    expect(itchBuildChoices(one, 'c')).toEqual([{ kind: 'single', label: 'Windows build · runs with Proton', sub: 'SaltmarshRadio_Setup.exe · v1.3 · setup program', value: '700 MB' }]);
  });

  it('the setup-program note says TV runs it silently only', () => {
    expect(itchSetupNoteTv('GE-Proton9-20')).toBe(
      'This build is a setup program. GRID downloads it, then runs it silently under GE-Proton9-20 and adds the game when it finishes. If it can’t run silently, the install stops and says why; the downloaded setup program is kept.',
    );
  });
});

describe('the game page (TVItchStore § Game page)', () => {
  const g = (over = {}) => storeGame({ source: 'itch', key: 'itch:1', store_id: '1', platforms: ['linux', 'windows'], ...over });

  it('installed: the build line, the setup line; no Verify, no Backup', () => {
    const inst = g({ installed: true, installed_platform: 'windows', via_installer: true, build_file: 'TinMoonDiner-Setup-0.9.exe', version: '0.9' });
    expect(itchRunLines(inst, null)).toEqual([
      { key: 'runs', segs: [{ text: 'Windows build', b: true }, { text: ' · runs with Proton' }] },
      { key: 'setup', segs: [{ text: 'Installed with its setup program' }] },
    ]);
    expect(itchRunLines(g({ installed: true, installed_platform: 'linux' }), null)[0].segs).toEqual([{ text: 'Runs natively · ' }, { text: 'Linux build', b: true }]);
    const acts = tvStoreButtons({ game: inst, status: st(), job: null, fromDrive: false }).map((b) => b.act);
    expect(acts).toEqual(['play', 'settings', 'uninstall']);
    const lines = tvLeftLines({ game: inst, nowSeconds: 0, lastPlayedAt: 0, compat: '', drive: null, onDrives: [] });
    expect(lines.map((l) => l.key)).toEqual(['played', 'runs', 'setup', 'nobk']);
    expect(lines.at(-1)!.segs[0].text).toBe('itch.io games can’t be backed up yet.');
    expect(tvFacts(inst).map((f) => f.term)).toEqual(['Store', 'Developer', 'Release', 'Build', 'Size', 'Version']);
    expect(itchBuildFact(inst, '')).toBe('TinMoonDiner-Setup-0.9.exe');
  });

  it('not installed: the default build’s line and how many builds', () => {
    expect(itchRunLines(g(), { title: 'Linux build · runs natively', count: 3 })).toEqual([
      { key: 'runs', segs: [{ text: 'Linux build', b: true }, { text: ' · runs natively' }] },
      { key: 'builds', segs: [{ text: '3 builds to choose from' }] },
    ]);
    expect(itchRunLines(g({ platforms: ['windows'] }), null)[0].segs).toEqual([{ text: 'Windows build', b: true }, { text: ' · runs with Proton' }]);
    expect(tvFacts(g(), 'paper-fox-run-linux.zip').find((f) => f.term === 'Build')?.value).toBe('paper-fox-run-linux.zip');
  });
});

describe('the Library header (TVItchStore § Library)', () => {
  it('Available shows “4 not shown” after the account chip; Installed does not', () => {
    expect(tvChips(st(), 'available').map((c) => c.text)).toEqual(['Signed in as ', '4 not shown']);
    expect(tvChips(st(), 'installed').map((c) => c.text)).toEqual(['Signed in as ']);
  });
});

describe('Downloads: a setup program with no silent mode (TVItchStore § Downloads)', () => {
  const failed = row({
    source_id: 'itch:48106',
    title: 'Saltmarsh Radio',
    kind: 'store_install',
    status: 'failed',
    failure: { code: 'installer_silent_failed', base_title: '', base_gog_id: '', kept: true, reason: 'its setup program has no silent mode' },
  });

  it('fails with its reason; the sheet offers Delete setup program, Dismiss and Open, no Retry', () => {
    expect(isItchNoSilent(failed)).toBe(true);
    expect(tvStoreLine(failed, '')).toBe(ITCH_NO_SILENT_LINE);
    expect(tvStoreListSub(failed)).toBe(ITCH_NO_SILENT_SUB);
    expect(tvStoreActions(failed, 'Saltmarsh Radio').map((a) => a.label)).toEqual(['Delete setup program', 'Dismiss', 'Open Saltmarsh Radio']);
    expect(itchNoSilentCard('Saltmarsh Radio')).toEqual({ text: 'Couldn’t install Saltmarsh Radio silently', sub: 'Its setup program has no silent mode.', error: true });
    expect(deleteInstallerWords(failed)).toEqual(itchDeleteSetupWords('Saltmarsh Radio'));
  });

  it('a known setup type that failed silently keeps TVStores’ rows: Retry and Delete installer', () => {
    const disk = row({ ...failed, failure: { ...failed.failure!, reason: 'there isn’t enough disk space' } });
    expect(isItchNoSilent(disk)).toBe(false);
    expect(deletesInstaller(disk)).toBe(true);
    expect(tvStoreActions(disk, 'Saltmarsh Radio').map((a) => a.act)).toEqual(['retry', 'delete_installer', 'dismiss', 'open']);
  });

  it('knows the failure by its reason code first, its words only without one', () => {
    const coded = row({ ...failed, failure: { ...failed.failure!, reason: '', reason_code: 'no_silent_mode' } });
    expect(isItchNoSilent(coded)).toBe(true);
    expect(tvStoreActions(coded, 'Saltmarsh Radio').map((a) => a.act)).toEqual(['delete_installer', 'dismiss', 'open']);
    // A code that says otherwise wins over the words.
    const disk = row({ ...failed, failure: { ...failed.failure!, reason_code: 'disk_full' } });
    expect(isItchNoSilent(disk)).toBe(false);
    expect(tvStoreActions(disk, 'Saltmarsh Radio').map((a) => a.act)).toEqual(['retry', 'delete_installer', 'dismiss', 'open']);
    expect(isItchNoSilent(row({ ...failed, failure: { ...failed.failure!, reason_code: null } }))).toBe(true);
    // Another store's row, or a row still running, is not this failure.
    expect(isItchNoSilent(row({ ...coded, source_id: 'gog:1' }))).toBe(false);
    expect(isItchNoSilent(row({ ...coded, status: 'installing' }))).toBe(false);
  });
});
