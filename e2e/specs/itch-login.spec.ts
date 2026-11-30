import { existsSync } from 'node:fs';
import net from 'node:net';
import { TRANSITION_TIMEOUT } from '../helpers/env.js';
import {
  butlerDir,
  CALLBACK_PORT,
  disconnectItch,
  FAKE_STORE_TOKEN,
  followAuthorize,
  ITCH,
  ITCH_BAD_KEY,
  ITCH_GOOD_CODE,
  itchControl,
  ITCH_SCOPES,
  itchUrl,
  LOGIN_TIMEOUT,
  openedUrls,
  openItchCard,
  signInWithKey,
  startApp,
  testId,
  waitOpenedUrl,
  waitPill,
  waitText,
} from '../helpers/itch.js';
import { waitForToast } from '../helpers/toasts.js';

/** Holds 127.0.0.1:41275 (another app) until the answer is closed. */
async function holdPort(): Promise<net.Server> {
  const server = net.createServer();
  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(CALLBACK_PORT, '127.0.0.1', () => resolve());
  });
  return server;
}

/** Sign in with itch.io; waits for the waiting box and answers the opened URL. */
async function startBrowserSignIn(): Promise<string> {
  const before = openedUrls().length;
  await $(testId('itch-sign-in')).click();
  await $(testId('itch-waiting')).waitForDisplayed({ timeout: LOGIN_TIMEOUT });
  return waitOpenedUrl(before);
}

/**
 * Stage `itch-login` (ItchStore README, "Settings › Game stores › itch.io
 * card"; docs/stores-itch-plan.md "User decisions"), on the card itself: a
 * busy port 41275 says so before anything opens, Cancel stops the wait, a
 * denial on itch.io shows on the card and in an error card, the API key is
 * refused and then accepted, Disconnect deletes butler's folder, and the
 * browser sign-in connects end to end (the authorize URL GRID opens, the
 * mock's redirect, GRID's loopback listener, butler's code exchange). It
 * leaves itch.io connected through the browser for `itch-login-restart`.
 */
describe('itch-login', () => {
  before(async () => {
    await startApp();
    await openItchCard();
  });

  it('starts not connected, with the two ways in and butler’s rows', async () => {
    await expect($(testId('store-card-pill-itch'))).toHaveText('Not connected');
    await expect($(testId('store-card-account-itch'))).toHaveText('Not signed in');
    await expect($(testId('itch-sign-in'))).toHaveText('Sign in with itch.io');
    await expect($(testId('itch-use-key'))).toHaveText('Use an API key instead');
    await expect($(testId('store-card-itch'))).toHaveText(expect.stringContaining('Sign in to itch.io to see the games you own'));
    await expect($(testId('store-card-itch'))).toHaveText(expect.stringContaining('butler · MIT · github.com/itchio/butler'));
    await expect($(testId('itch-signin-error'))).not.toExist();
  });

  it('port 41275 busy: the card says so at once, nothing opens, the button stays Sign in', async () => {
    const before = openedUrls().length;
    const held = await holdPort();
    try {
      await $(testId('itch-sign-in')).click();
      await waitText('itch-signin-error', ITCH.portBusy, LOGIN_TIMEOUT);
    } finally {
      await new Promise<void>((resolve) => held.close(() => resolve()));
    }
    await expect($(testId('itch-waiting'))).not.toExist();
    await expect($(testId('itch-sign-in'))).toHaveText('Sign in with itch.io');
    await expect($(testId('store-card-pill-itch'))).toHaveText('Not connected');
    expect(openedUrls().length).toBe(before);
  });

  it('Cancel while waiting stops the wait: back to the two buttons, no error, the listener is gone', async () => {
    const url = await startBrowserSignIn();
    await expect($(testId('store-card-pill-itch'))).toHaveText(expect.stringContaining('Signing in…'));
    await expect($(testId('itch-waiting'))).toHaveText(expect.stringContaining('Waiting for your browser'));
    // The authorize page GRID opened is the mock's, with GRID's PKCE request.
    const authorize = new URL(url);
    expect(authorize.origin).toBe(new URL(itchUrl()).origin);
    expect(authorize.pathname).toBe('/user/oauth');
    expect(authorize.searchParams.get('code_challenge_method')).toBe('S256');
    expect(authorize.searchParams.get('scope')).toBe(ITCH_SCOPES);
    expect(authorize.searchParams.get('redirect_uri')).toBe(`http://127.0.0.1:${CALLBACK_PORT}/itch/callback`);
    await waitForToast('Opening itch.io in your browser…');

    await $(testId('itch-cancel')).click();
    await $(testId('itch-waiting')).waitForExist({ reverse: true, timeout: LOGIN_TIMEOUT });
    await waitPill('Not connected');
    await expect($(testId('itch-signin-error'))).not.toExist();
    await expect($(testId('itch-sign-in'))).toHaveText('Sign in with itch.io');
    // The browser finishing late reaches no one: the listener closed.
    let refused = false;
    try {
      await followAuthorize(url);
    } catch {
      refused = true;
    }
    expect(refused).toBe(true);
    await expect($(testId('store-card-pill-itch'))).toHaveText('Not connected');
  });

  it('denied on itch.io: the denied line, an error card with Try again, still not connected', async () => {
    await itchControl('deny');
    try {
      const url = await startBrowserSignIn();
      const { callback } = await followAuthorize(url);
      expect(callback.searchParams.get('error')).toBe('access_denied');
      await waitText('itch-signin-error', ITCH.denied, LOGIN_TIMEOUT);
    } finally {
      await itchControl('allow');
    }
    await waitForToast(/^itch\.io sign-in was denied/);
    await expect($(testId('itch-waiting'))).not.toExist();
    await expect($(testId('itch-sign-in'))).toHaveText('Try again');
    await expect($(testId('store-card-pill-itch'))).toHaveText('Not connected');
  });

  it('API key: a key itch.io refuses says so on the form', async () => {
    await signInWithKey(ITCH_BAD_KEY);
    await waitText('itch-key-error', ITCH.badKey, LOGIN_TIMEOUT);
    await expect($(testId('store-card-pill-itch'))).toHaveText('Not connected');
    // The form stays, with the key still there to fix.
    await expect($(testId('itch-key-form'))).toBeDisplayed();
  });

  it('API key: the good key connects; Signed in with an API key', async () => {
    await $(testId('itch-key-field')).clearValue();
    await signInWithKey(FAKE_STORE_TOKEN);
    await waitPill('Connected');
    await expect($(testId('itch-key-form'))).not.toExist();
    await expect($(testId('store-card-account-itch'))).toHaveText(`Signed in as ${ITCH.account}`);
    await waitText('itch-signed-in-with', ITCH.signedInKey);
    await waitForToast(`Connected to itch.io as ${ITCH.account}`);
    await waitText('store-card-owned-itch', /^4 · 0 installed · updated /, LOGIN_TIMEOUT);
    await waitText('itch-not-shown', ITCH.notShown);
    expect(existsSync(butlerDir())).toBe(true);
  });

  it('Disconnect deletes butler’s folder and signs out', async () => {
    await $(testId('store-disconnect-itch')).click();
    await expect($(testId('store-disconnect-confirm-itch'))).toHaveText(
      expect.stringContaining('Disconnect itch.io? GRID signs butler out of itch.io and deletes butler and its files'),
    );
    await disconnectItch();
    await waitForToast(ITCH.disconnected);
    expect(existsSync(butlerDir())).toBe(false);
    await expect($(testId('store-card-account-itch'))).toHaveText('Not signed in');
    await expect($(testId('itch-sign-in'))).toHaveText('Sign in with itch.io');
  });

  it('signs in through the browser end to end: the code reaches butler, the card shows connected', async () => {
    const url = await startBrowserSignIn();
    const { callback, status } = await followAuthorize(url);
    expect(callback.searchParams.get('code')).toBe(ITCH_GOOD_CODE);
    expect(callback.searchParams.get('state')).toBe(new URL(url).searchParams.get('state'));
    expect(status).toBe(200);
    await waitPill('Connected');
    await expect($(testId('itch-waiting'))).not.toExist();
    await expect($(testId('store-card-account-itch'))).toHaveText(`Signed in as ${ITCH.account}`);
    await waitText('itch-signed-in-with', ITCH.signedInBrowser);
    await waitForToast(`Connected to itch.io as ${ITCH.account}`);
    await waitForToast('itch.io: 4 games found · 4 to install', { timeout: LOGIN_TIMEOUT });
    await expect($(testId('store-show-itch'))).toHaveText('Show in Library');
    expect(existsSync(butlerDir())).toBe(true);
  });

  it('Show in Library opens itch.io › Installed', async () => {
    await $(testId('store-show-itch')).click();
    await waitText('library-title', 'itch.io · Installed', TRANSITION_TIMEOUT);
  });
});
