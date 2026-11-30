import { ITCH, ITCH_SCOPES, LOGIN_TIMEOUT, openItchCard, readConfig, signInWithBrowser, startApp, waitPill, waitText } from '../helpers/itch.js';

/**
 * Stage `itch-rescope` (docs/stores-itch-plan.md: the `game:view:uploads`
 * scope; `[stores.itch] browser_scopes`), first spec: a browser sign-in
 * asks for today's scopes and saves them. Before the next spec,
 * seed/itch-seed.mjs (`itch-rescope-b`) rewrites the saved scopes to the
 * ones GRID asked for before game:view:uploads.
 */
describe('itch-rescope-a', () => {
  before(async () => {
    await startApp();
    await openItchCard();
  });

  it('a browser sign-in asks for today’s scopes and saves them', async () => {
    const url = await signInWithBrowser();
    expect(url.searchParams.get('scope')).toBe(ITCH_SCOPES);
    await waitPill('Connected');
    await waitText('itch-signed-in-with', ITCH.signedInBrowser);
    await waitText('store-card-owned-itch', /^4 · 0 installed · updated /, LOGIN_TIMEOUT);
    await browser.waitUntil(() => readConfig().includes(`browser_scopes = "${ITCH_SCOPES}"`), {
      timeout: LOGIN_TIMEOUT,
      timeoutMsg: 'config.toml never saved the browser sign-in’s scopes',
    });
  });
});
