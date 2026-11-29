import { createHash } from 'node:crypto';
import { readdirSync, statSync, existsSync } from 'node:fs';
import path from 'node:path';
import { dataDir } from '../helpers/env.js';
import { clearStoreEvents, recordStoreEvents, storeEvents } from '../helpers/gogLogin.js';
import {
  butlerDir,
  butlerSecrets,
  confirmInstall,
  disconnectItch,
  FAKE_STORE_TOKEN,
  filesContaining,
  filesUnder,
  followAuthorize,
  invoke,
  ITCH_GOOD_CODE,
  openedUrls,
  openInstallDialog,
  openItchCard,
  startApp,
  testId,
  waitOpenedUrl,
  waitPill,
} from '../helpers/itch.js';
import { waitForToast } from '../helpers/toasts.js';

/** mock-itch.mjs's request log (method and path only). */
const ITCH_REQUEST_LOG = path.join(path.dirname(new URL(import.meta.url).pathname), '..', 'last-run-itch-requests.log');

/** Every folder under `dir`, `dir` itself included. */
function foldersUnder(dir: string): string[] {
  const out = [dir];
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) out.push(...foldersUnder(full));
  }
  return out;
}

/**
 * Types the key into the card's form from inside the page, built there from
 * its parts: a WebDriver `setValue` would put the whole key in the wdio
 * command log this spec scans.
 */
async function typeKeyInPage(): Promise<void> {
  await browser.execute(() => {
    const field = document.querySelector('[data-testid="itch-key-field"]') as HTMLInputElement;
    field.value = ['FAKE', 'STORE', 'TOKEN', 'not', 'real'].join('-');
    field.dispatchEvent(new Event('input', { bubbles: true }));
  });
}

/** What the browser step used: the state and challenge from the URL GRID opened. */
const seen = { state: '', challenge: '' };

/**
 * Stage `itch-secrets` (AGENTS.md "Secrets", the store-token exception for
 * butler; docs/stores-itch-plan.md "Credential storage"), with RUST_LOG=debug:
 * after a sign-in with a key, a Disconnect, a browser sign-in and an install,
 * no log GRID wrote or forwarded (the app's output and every IPC answer, as
 * the wdio logs hold them; the mock's request log), no file in its data
 * folder, and no event or command answer holds the API key (outside
 * butler's own folder), the OAuth code, the PKCE verifier or state, or any
 * of butler's RPC secrets (the fake butler prints each only on its listen
 * line and records it for this spec, E2E_BUTLER_SECRETS_FILE). butler's
 * folder is owner-only, and Disconnect deletes it with the key.
 */
describe('itch-secrets', () => {
  before(async () => {
    await startApp();
    await recordStoreEvents();
    await clearStoreEvents();
    await openItchCard();
  });

  it('signs in with an API key', async () => {
    await $(testId('itch-use-key')).click();
    await $(testId('itch-key-field')).waitForDisplayed();
    await typeKeyInPage();
    await $(testId('itch-key-connect')).waitForEnabled();
    await $(testId('itch-key-connect')).click();
    await waitPill('Connected');
  });

  it('Disconnect deletes butler’s folder with the key in it', async () => {
    expect(filesContaining(filesUnder(butlerDir()), FAKE_STORE_TOKEN).length).toBeGreaterThan(0);
    await disconnectItch();
    expect(existsSync(butlerDir())).toBe(false);
    expect(filesContaining(filesUnder(dataDir()), FAKE_STORE_TOKEN)).toEqual([]);
  });

  it('signs in through the browser; butler got the verifier that matches the challenge', async () => {
    const before = openedUrls().length;
    await $(testId('itch-sign-in')).click();
    const url = new URL(await waitOpenedUrl(before));
    seen.state = url.searchParams.get('state') ?? '';
    seen.challenge = url.searchParams.get('code_challenge') ?? '';
    expect(seen.state.length).toBeGreaterThan(15);
    const { callback } = await followAuthorize(url.toString());
    expect(callback.searchParams.get('code')).toBe(ITCH_GOOD_CODE);
    await waitPill('Connected');
    const verifiers = butlerSecrets().filter((s) => s.kind === 'code-verifier');
    expect(verifiers.length).toBe(1);
    expect(createHash('sha256').update(verifiers[0].value).digest('base64url')).toBe(seen.challenge);
  });

  it('installs a game through butler', async () => {
    await openInstallDialog('Moss Courier');
    await confirmInstall();
    await waitForToast('Moss Courier installed', { timeout: 30_000 });
    await openItchCard();
  });

  it('butler’s folder is owner-only, and only it holds the key', async () => {
    const files = filesUnder(butlerDir());
    expect(files.length).toBeGreaterThan(0);
    for (const file of files) expect({ file, mode: statSync(file).mode & 0o077 }).toEqual({ file, mode: 0 });
    for (const dir of foldersUnder(butlerDir())) expect({ dir, mode: statSync(dir).mode & 0o077 }).toEqual({ dir, mode: 0 });
    expect(filesContaining(files, FAKE_STORE_TOKEN).length).toBeGreaterThan(0);
    const outside = filesUnder(dataDir(), [path.relative(dataDir(), butlerDir())]);
    expect(filesContaining(outside, FAKE_STORE_TOKEN)).toEqual([]);
  });

  it('no file, log, event or answer holds the code, the verifier, the state or butler’s RPC secrets', async () => {
    const secrets = butlerSecrets();
    const rpc = secrets.filter((s) => s.kind === 'rpc-secret').map((s) => s.value);
    // The browser sign-in and the key sign-in each started butler.
    expect(rpc.length).toBeGreaterThanOrEqual(2);
    const needles: [string, string][] = [
      ['the OAuth code', ITCH_GOOD_CODE],
      ['the PKCE state', seen.state],
      ['the PKCE verifier', secrets.find((s) => s.kind === 'code-verifier')!.value],
      ...rpc.map((value, i): [string, string] => [`butler's RPC secret #${i + 1}`, value]),
    ];

    const data = filesUnder(dataDir());
    const logDir = process.env.E2E_WDIO_LOG_DIR;
    const logs = [...(logDir ? filesUnder(logDir) : []), ITCH_REQUEST_LOG].filter((f) => existsSync(f));
    expect(logs.length).toBeGreaterThan(1);
    const events = JSON.stringify([
      await storeEvents('store-login'),
      await storeEvents('store-notice'),
      await storeEvents('stores-changed'),
      await invoke('stores_status'),
      await invoke('store_library', { source: 'itch' }),
    ]);
    for (const [what, needle] of needles) {
      expect({ what, files: filesContaining(data, needle) }).toEqual({ what, files: [] });
      expect({ what, logs: filesContaining(logs, needle) }).toEqual({ what, logs: [] });
      expect({ what, inEvents: events.includes(needle) }).toEqual({ what, inEvents: false });
    }
    // The key never left butler's folder: not in a log, an event or an answer.
    expect(filesContaining(logs, FAKE_STORE_TOKEN)).toEqual([]);
    expect(events).not.toContain(FAKE_STORE_TOKEN);
  });

  it('Disconnect at the end removes butler’s folder; the installed game stays', async () => {
    await disconnectItch();
    expect(existsSync(butlerDir())).toBe(false);
    expect(filesContaining(filesUnder(dataDir()), FAKE_STORE_TOKEN)).toEqual([]);
    await expect($(testId('store-card-account-itch'))).toHaveText('Not signed in · 1 game installed here');
  });
});
