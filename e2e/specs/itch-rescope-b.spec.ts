import {
  ITCH,
  ITCH_SCOPES,
  LOGIN_TIMEOUT,
  openItchCard,
  readConfig,
  signInWithBrowser,
  startApp,
  testId,
  waitPill,
  waitText,
} from '../helpers/itch.js';
import { waitForToast } from '../helpers/toasts.js';

/**
 * Stage `itch-rescope`, second spec: the app starts on a browser login
 * whose saved scopes (`browser_scopes = "profile:me profile:owned"`, written
 * by seed/itch-seed.mjs `itch-rescope-b`) lack game:view:uploads. itch.io
 * reads Login expired (Sign in again) without asking butler, with no
 * Collections row; signing in through the browser again asks for today's
 * scopes, saves them and connects. `itch-rescope-c` checks it stays so.
 */
describe('itch-rescope-b', () => {
  before(async () => {
    await startApp();
  });

  it('an older browser sign-in reads Login expired, with Sign in again and no Collections', async () => {
    expect(readConfig()).toContain('browser_scopes = "profile:me profile:owned"');
    await expect($(testId('library-rail-itch-collections'))).not.toExist();
    await openItchCard();
    await waitPill('Login expired');
    await waitText('store-expired-itch', /^Your itch\.io login expired\./, LOGIN_TIMEOUT);
    await expect($(testId('store-card-account-itch'))).toHaveText(`Signed in as ${ITCH.account}`);
    await expect($(testId('itch-sign-in'))).toHaveText('Sign in with itch.io');
    await expect($(testId('store-show-itch'))).not.toExist();
    await expect($(testId('library-rail-itch-collections'))).not.toExist();
  });

  it('signing in through the browser again asks for game:view:uploads, saves the scopes and connects', async () => {
    const url = await signInWithBrowser();
    expect(url.searchParams.get('scope')).toBe(ITCH_SCOPES);
    expect((url.searchParams.get('scope') ?? '').split(' ')).toContain('game:view:uploads');
    await waitPill('Connected');
    await expect($(testId('store-expired-itch'))).not.toExist();
    await waitText('itch-signed-in-with', ITCH.signedInBrowser);
    await waitForToast(`Signed in to itch.io as ${ITCH.account}`);
    await browser.waitUntil(() => readConfig().includes(`browser_scopes = "${ITCH_SCOPES}"`), {
      timeout: LOGIN_TIMEOUT,
      timeoutMsg: 'config.toml never saved today’s scopes',
    });
  });
});
