import { ITCH, LOGIN_TIMEOUT, openItchCard, startApp, testId, waitPill, waitText } from '../helpers/itch.js';

/**
 * Stage `itch-rescope`, third spec: the app starts again on the browser
 * sign-in `itch-rescope-b` made with today's scopes. Sign in again was a
 * one-time ask: itch.io is connected, through butler's saved login.
 */
describe('itch-rescope-c', () => {
  before(async () => {
    await startApp();
    await openItchCard();
  });

  it('stays connected after a restart: Sign in again was asked once', async () => {
    await waitPill('Connected');
    await waitText('itch-signed-in-with', ITCH.signedInBrowser);
    await waitText('store-card-owned-itch', /^4 · 0 installed · updated /, LOGIN_TIMEOUT);
    await expect($(testId('store-expired-itch'))).not.toExist();
    await expect($(testId('itch-sign-in'))).not.toExist();
  });
});
