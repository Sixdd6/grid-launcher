import { writeFileSync } from 'node:fs';
import path from 'node:path';
import { butlerDir, ITCH, LOGIN_TIMEOUT, openItchCard, startApp, testId, waitPill, waitText } from '../helpers/itch.js';

/**
 * Stage `itch-login`, second spec: the app starts again on what
 * `itch-login` left (signed in through the browser). butler's saved login
 * (`Profile.UseSavedLogin`) keeps itch.io connected, with no sign-in. At the
 * end the fake butler's `.fake-saved-login-fail` marker is set, so the next
 * start (`itch-login-expired`) finds the login revoked.
 */
describe('itch-login-restart', () => {
  before(async () => {
    await startApp();
    await openItchCard();
  });

  it('is still connected after a restart, through butler’s saved login', async () => {
    await waitPill('Connected');
    await expect($(testId('store-card-account-itch'))).toHaveText(`Signed in as ${ITCH.account}`);
    await waitText('itch-signed-in-with', ITCH.signedInBrowser);
    await waitText('store-card-owned-itch', /^4 · 0 installed · updated /, LOGIN_TIMEOUT);
    await expect($(testId('itch-sign-in'))).not.toExist();
  });

  it('butler’s saved login stops working (the next start finds it revoked)', async () => {
    writeFileSync(path.join(butlerDir(), '.fake-saved-login-fail'), '');
  });
});
