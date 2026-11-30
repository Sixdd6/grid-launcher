/**
 * Shared steps for the desktop itch.io specs (ItchStore README;
 * docs/stores-itch-plan.md Phase 5). They run against the mock itch.io
 * (`e2e/mock-romm/mock-itch.mjs`: the OAuth authorize page, which redirects
 * to GRID's loopback listener with `FAKE-ITCH-CODE-not-real`), the fake
 * butlerd (`e2e/fake-tools/butler.mjs`, its account and games from
 * `e2e/fixtures-itch/library.json`) and the seed (`e2e/seed/itch-seed.mjs`),
 * wired by the itch stages of `scripts/e2e.sh`.
 *
 * itch.io has no login window: Sign in with itch.io opens the authorize
 * page in the system browser, which an e2e build records in
 * `E2E_OPENED_URLS_FILE` instead. A spec plays the browser: it reads the
 * URL, GETs it from node and follows the mock's 302 to the real listener on
 * 127.0.0.1:41275.
 */
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { dataDir, TRANSITION_TIMEOUT } from './env.js';
import { closeWithEscape, coverTags, detailsLine, startApp } from './epic.js';
import { openDownloads, openStoresSettings, testId, testIdPrefix, waitForDownloadLine } from './gog.js';
import { FAKE_STORE_TOKEN, filesContaining, filesUnder, LOGIN_TIMEOUT } from './gogLogin.js';
import { invoke } from './tv.js';

export {
  closeWithEscape,
  coverTags,
  detailsLine,
  FAKE_STORE_TOKEN,
  filesContaining,
  filesUnder,
  invoke,
  LOGIN_TIMEOUT,
  openDownloads,
  openStoresSettings,
  startApp,
  testId,
  testIdPrefix,
  waitForDownloadLine,
};

/** The code the mock itch.io hands out (a fixture, not a secret). */
export const ITCH_GOOD_CODE = 'FAKE-ITCH-CODE-not-real';
/** A key the fake butler refuses (itch.io's 403). */
export const ITCH_BAD_KEY = 'FAKE-E2E-TOKEN-wrong';
/** GRID's one registered redirect (and the port the browser sign-in needs). */
export const CALLBACK_PORT = 41275;

/** The fixture's account and games (e2e/fixtures-itch/library.json). */
export const ITCH = {
  account: 'grid-tester',
  /** Shown: games and tools with a build this computer can run. */
  shown: ['Brine Keeper', 'Lantern Drift', 'Moss Courier', 'Tin Lighthouse'],
  /** Hidden: an HTML5 game and a soundtrack. */
  hidden: ['Pocket Orbit', 'Quiet Tides (Soundtrack)'],
  notShown: '1 browser game (HTML5 or Flash), 1 page that isn’t a game. GRID lists only games it can install.',
  signedInBrowser: 'itch.io in your browser · butler keeps the login in GRID’s data folder',
  signedInKey: 'An API key · butler keeps the login in GRID’s data folder',
  portBusy: 'itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key.',
  denied: 'You didn’t allow GRID on itch.io, so nothing changed. Try again, or sign in with an API key.',
  badKey: 'itch.io didn’t accept that key. Check that you copied all of it, or make a new one.',
  disconnected: 'itch.io disconnected. Its login and butler were deleted; installed games stay.',
} as const;

/** GRID's butler folder (`butler.db` with the credential lives here). */
export const butlerDir = (): string => path.join(dataDir(), 'stores', 'butler');

export const itchUrl = (): string => {
  const value = process.env.E2E_ITCH_URL;
  if (!value) throw new Error('E2E_ITCH_URL is not set: run the itch groups through scripts/e2e.sh');
  return value;
};

// ── The browser step ────────────────────────────────────────────────────

const openedFile = (): string => {
  const value = process.env.E2E_OPENED_URLS_FILE;
  if (!value) throw new Error('E2E_OPENED_URLS_FILE is not set: run the itch groups through scripts/e2e.sh');
  return value;
};

/** Every URL the app opened "in the browser" so far, oldest first. */
export function openedUrls(): string[] {
  const file = openedFile();
  return existsSync(file) ? readFileSync(file, 'utf8').split('\n').filter((l) => l !== '') : [];
}

/** Waits for the URL the app opens after `before` of them, and answers it. */
export async function waitOpenedUrl(before: number): Promise<string> {
  let url = '';
  await browser.waitUntil(
    async () => {
      url = openedUrls()[before] ?? '';
      return url !== '';
    },
    { timeout: LOGIN_TIMEOUT, timeoutMsg: 'the app never opened itch.io in the browser' },
  );
  return url;
}

/**
 * Plays the browser: GETs the authorize URL from node and follows the
 * mock's 302 to GRID's loopback listener. Answers the redirect target (with
 * its `code` or `error` and `state`) and the listener's status.
 */
export async function followAuthorize(url: string): Promise<{ callback: URL; status: number }> {
  const authorize = await fetch(url, { redirect: 'manual' });
  expect(authorize.status).toBe(302);
  const location = authorize.headers.get('location') ?? '';
  const callback = new URL(location);
  expect(callback.origin).toBe(`http://127.0.0.1:${CALLBACK_PORT}`);
  const answer = await fetch(callback, { redirect: 'manual' });
  await answer.text();
  return { callback, status: answer.status };
}

export async function itchControl(route: 'deny' | 'allow'): Promise<void> {
  await fetch(`${itchUrl()}/__e2e__/${route}`, { method: 'POST' });
}

// ── The itch.io card (Settings › Game stores) ───────────────────────────

/** Opens Settings › Game stores and waits for the itch.io card. */
export async function openItchCard(): Promise<void> {
  await openStoresSettings();
  await $(testId('store-card-itch')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
}

/** The card's pill text ("Connected", "Not connected", "Signing in…", "Login expired"). */
export async function itchPill(): Promise<string> {
  return (await $(testId('store-card-pill-itch')).getText()).trim();
}

export async function waitPill(text: string, timeout = LOGIN_TIMEOUT): Promise<void> {
  await browser.waitUntil(async () => (await itchPill()) === text, {
    timeout,
    timeoutMsg: `the itch.io card never read ${text} (it reads ${await itchPill().catch(() => '?')})`,
  });
}

/** Signs in with an API key through the card's key form (the card must show its sign-in part). */
export async function signInWithKey(key: string): Promise<void> {
  if (!(await $(testId('itch-key-form')).isExisting())) await $(testId('itch-use-key')).click();
  const field = $(testId('itch-key-field'));
  await field.waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
  await field.setValue(key);
  await $(testId('itch-key-connect')).waitForEnabled({ timeout: TRANSITION_TIMEOUT });
  await $(testId('itch-key-connect')).click();
}

/** Disconnect… then Disconnect on the card's inline confirm. */
export async function disconnectItch(): Promise<void> {
  if (!(await $(testId('store-disconnect-confirm-itch')).isExisting())) await $(testId('store-disconnect-itch')).click();
  await $(testId('store-disconnect-go-itch')).click();
  await waitPill('Not connected', TRANSITION_TIMEOUT);
}

// ── The Library ─────────────────────────────────────────────────────────

/** Opens Library › itch.io › <part>. */
export async function openItch(part: 'installed' | 'available'): Promise<void> {
  const pill = await $('button=Library');
  if (await pill.isExisting()) await pill.click();
  const row = await $(testId(`library-rail-store-itch-${part}`));
  await row.waitForExist({ timeout: TRANSITION_TIMEOUT, timeoutMsg: `Library › itch.io › ${part} never appeared in the rail` });
  await row.click();
  await expect($(testId('library-title'))).toHaveText(expect.stringContaining('itch.io'));
}

export function itchCards() {
  return $$(testIdPrefix('library-store-card-itch-'));
}

/** Every itch.io cover's title, in grid order. */
export async function itchTitles(): Promise<string[]> {
  const out: string[] = [];
  for (const card of await itchCards()) out.push((await card.$('.label').getText()).trim());
  return out;
}

/** Waits for the itch.io covers on screen to be exactly `titles` (any order). */
export async function waitItchTitles(titles: readonly string[], timeout = TRANSITION_TIMEOUT): Promise<void> {
  const want = [...titles].sort().join('|');
  let seen: string[] = [];
  await browser
    .waitUntil(
      async () => {
        seen = (await itchTitles().catch(() => [])).sort();
        return seen.join('|') === want;
      },
      { timeout },
    )
    .catch(() => {
      throw new Error(`the itch.io covers never were ${want} (saw ${seen.join('|')})`);
    });
}

/** The cover with `title`, and its badge (the suffix of its test ids). */
export async function itchCard(title: string): Promise<{ card: WebdriverIO.Element; badge: string }> {
  let found: WebdriverIO.Element | null = null;
  await browser.waitUntil(
    async () => {
      for (const card of await itchCards()) {
        if ((await card.$('.label').getText()).trim() === title) {
          found = card;
          return true;
        }
      }
      return false;
    },
    { timeout: TRANSITION_TIMEOUT, timeoutMsg: `no itch.io cover titled ${title}` },
  );
  const card = found as unknown as WebdriverIO.Element;
  const badge = ((await card.getAttribute('data-testid')) ?? '').replace('library-store-card-', '');
  return { card, badge };
}

/** Opens Details for the cover with `title`; answers its badge. */
export async function openItchDetails(title: string): Promise<string> {
  const { card, badge } = await itchCard(title);
  await card.click();
  await $(testId('store-details')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
  return badge;
}

/** Opens the install dialog from an Available cover's Install. */
export async function openInstallDialog(title: string): Promise<void> {
  await openItch('available');
  const { badge } = await itchCard(title);
  await $(testId(`library-store-card-${badge}`)).moveTo();
  await $(testId(`card-primary-${badge}`)).click();
  await $(testId('store-install-dialog')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
  await expect($(testId('store-install-download'))).toHaveText(/ to download$/);
}

/** Install in the open dialog; waits for it to close. */
export async function confirmInstall(): Promise<void> {
  await $(testId('store-install-go')).waitForEnabled({ timeout: TRANSITION_TIMEOUT });
  await $(testId('store-install-go')).click();
  await $(testId('store-install-dialog')).waitForExist({ reverse: true, timeout: TRANSITION_TIMEOUT });
}

// ── What the stand-ins recorded ─────────────────────────────────────────

/** The fake Linux game's runs (`<its path> <its args>`, one per line). */
export function gameRuns(): string[] {
  const file = process.env.E2E_ITCH_GAME_LOG ?? path.join(dataDir(), 'itch-game-argv.log');
  return existsSync(file) ? readFileSync(file, 'utf8').split('\n').filter((l) => l !== '') : [];
}

/** The umu-run / wine stand-ins' runs (seed/itch-seed.mjs): argv and env lines. */
export function compatRuns(): { argv: string[]; env: string[] }[] {
  const read = (name: string) => {
    const file = path.join(dataDir(), name);
    return existsSync(file) ? readFileSync(file, 'utf8').split('---\n').slice(0, -1) : [];
  };
  const env = read('itch-compat-env.log');
  return read('itch-compat-argv.log').map((run, i) => ({
    argv: run.split('\n').slice(0, -1),
    env: (env[i] ?? '').split('\n').filter((l) => l !== ''),
  }));
}

/** The fake butler's record of the values GRID must never echo (its RPC secrets, the PKCE verifiers). */
export function butlerSecrets(): { kind: string; value: string }[] {
  const file = process.env.E2E_BUTLER_SECRETS_FILE;
  if (!file || !existsSync(file)) return [];
  return readFileSync(file, 'utf8')
    .split('\n')
    .filter((l) => l !== '')
    .map((l) => JSON.parse(l) as { kind: string; value: string });
}

/** Waits until a Details line or button reads `text`. */
export async function waitText(id: string, text: string | RegExp, timeout = TRANSITION_TIMEOUT): Promise<void> {
  let last = '';
  await browser
    .waitUntil(
      async () => {
        last = (await $(testId(id)).getText().catch(() => '')).trim();
        return typeof text === 'string' ? last === text : text.test(last);
      },
      { timeout },
    )
    .catch(() => {
      throw new Error(`${id} never read ${String(text)} (it reads ${JSON.stringify(last)})`);
    });
}

export { downloadLines } from './gog.js';

// ── Browser sign-in and Collections ─────────────────────────────────────

/** The OAuth scopes GRID asks for now (crates/grid-core `ITCH_SCOPES`). */
export const ITCH_SCOPES = 'profile:me profile:owned game:view:uploads';

/** The fixture's collections (fixtures-itch/library.json "collections"). */
export const COLS = {
  cozy: { id: 51001, title: 'Cozy picks' },
  someday: { id: 51002, title: 'Someday' },
  /** Glass Harbor's itch.io page (Buy on itch.io opens it). */
  glassHarborUrl: 'https://fourth-fake-dev.itch.io/glass-harbor',
} as const;

/**
 * Sign in with itch.io on the card, then plays the browser to the end.
 * Answers the authorize URL GRID opened. The card must show its sign-in part.
 */
export async function signInWithBrowser(): Promise<URL> {
  const before = openedUrls().length;
  await $(testId('itch-sign-in')).click();
  const url = await waitOpenedUrl(before);
  const { status } = await followAuthorize(url);
  expect(status).toBe(200);
  return new URL(url);
}

/** The profile's config.toml, as text. */
export function readConfig(): string {
  return readFileSync(path.join(dataDir(), 'config.toml'), 'utf8');
}

/** Opens Library › itch.io › Collections (the overview). */
export async function openItchCollections(): Promise<void> {
  const pill = await $('button=Library');
  if (await pill.isExisting()) await pill.click();
  const row = await $(testId('library-rail-itch-collections'));
  await row.waitForExist({ timeout: TRANSITION_TIMEOUT, timeoutMsg: 'Library › itch.io › Collections never appeared in the rail' });
  await row.click();
  await waitText('library-title', /^itch\.io\s*· Collections$/);
}
