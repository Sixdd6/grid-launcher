import {
  FAKE_STORE_TOKEN,
  ITCH,
  LOGIN_TIMEOUT,
  openItchCard,
  signInWithKey,
  startApp,
  testId,
  waitPill,
  waitText,
} from '../helpers/itch.js';
import { waitForToast } from '../helpers/toasts.js';

/**
 * Stage `itch-login`, third spec: butler's saved login fails at start
 * (`.fake-saved-login-fail`, set by `itch-login-restart`), so the card reads
 * Login expired, with the warning, the sign-in part and the connected rows
 * without Show in Library. A key signs in again ("Signed in to itch.io as …").
 */
describe('itch-login-expired', () => {
  before(async () => {
    await startApp();
    await openItchCard();
  });

  it('reads Login expired, with the warning and both ways in', async () => {
    await waitPill('Login expired');
    await waitText('store-expired-itch', /^Your itch\.io login expired\./, LOGIN_TIMEOUT);
    await expect($(testId('store-card-account-itch'))).toHaveText(`Signed in as ${ITCH.account}`);
    await expect($(testId('itch-sign-in'))).toHaveText('Sign in with itch.io');
    await expect($(testId('itch-use-key'))).toHaveText('Use an API key instead');
    await expect($(testId('store-show-itch'))).not.toExist();
    await expect($(testId('store-disconnect-itch'))).toExist();
  });

  it('an API key signs in again', async () => {
    await signInWithKey(FAKE_STORE_TOKEN);
    await waitPill('Connected');
    await expect($(testId('store-expired-itch'))).not.toExist();
    await waitText('itch-signed-in-with', ITCH.signedInKey);
    await waitForToast(`Signed in to itch.io as ${ITCH.account}`);
    await expect($(testId('store-show-itch'))).toExist();
  });
});
