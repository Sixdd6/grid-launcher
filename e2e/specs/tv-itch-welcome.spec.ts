import { APP_START_TIMEOUT, TRANSITION_TIMEOUT } from '../helpers/env.js';
import { followAuthorize, ITCH, ITCH_GOOD_CODE, openedUrls, waitOpenedUrl } from '../helpers/itch.js';
import { connectPad, key, XBOX_PAD } from '../helpers/tv.js';
import { captureErrors, moveTo, pageErrors, testId, waitGone, waitText } from '../helpers/tvDetails.js';
import { tapK, waitNotice } from '../helpers/tvBackups.js';

/**
 * Stage `tv-itch`, the welcome (TVItchStore README, "Connect itch.io… …
 * and the welcome's itch.io row all open this page"): `--tv` on a profile
 * whose welcome isn't done (seed/itch-seed.mjs `tv-itch-welcome`). Step 2
 * has an itch.io row with the welcome's words; A opens the itch.io page,
 * whose Sign in with itch.io finishes in the browser (the spec follows the
 * URL GRID opened to the mock and back to GRID's listener): the waiting
 * page closes by itself, the card says connected, and the welcome's row
 * reads Connected.
 */
describe('tv-itch-welcome: the welcome’s itch.io row', () => {
  before(async () => {
    await $(testId('tv-welcome')).waitForDisplayed({ timeout: APP_START_TIMEOUT, timeoutMsg: 'TV mode never showed the welcome' });
    await captureErrors();
    await connectPad(XBOX_PAD);
  });

  after(async () => {
    expect(await pageErrors()).toEqual([]);
  });

  it('step 2 has an itch.io row: “Sign in on itch.io in your browser, or use an API key.”, not connected', async () => {
    await moveTo('w-next', 'ArrowDown');
    await key('Enter');
    await $(testId('tv-welcome-stores')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT, timeoutMsg: 'Next never showed step 2' });
    await waitText('tv-welcome-row-itch-sub', 'Sign in on itch.io in your browser, or use an API key.');
    await waitText('tv-welcome-row-itch-pill', 'Not connected');
  });

  it('A on the row opens the itch.io page; Sign in with itch.io finishes in the browser and the page shows connected', async () => {
    await tapK('w-itch');
    await $(testId('tv-itch-page')).waitForExist({ timeout: TRANSITION_TIMEOUT, timeoutMsg: 'the itch.io page never opened' });
    await waitText('tv-rows-main', 'Sign in with itch.io');
    const before = openedUrls().length;
    await key('m');
    await $(testId('tv-itch-wait')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    const { callback } = await followAuthorize(await waitOpenedUrl(before));
    expect(callback.searchParams.get('code')).toBe(ITCH_GOOD_CODE);
    await waitGone('tv-itch-wait');
    await waitNotice(`Connected to itch.io as ${ITCH.account}`, 15_000);
    await waitText('tv-rows-sub', `Signed in as ${ITCH.account}`);
  });

  it('back on the welcome, the itch.io row reads Connected', async () => {
    await key('Escape');
    await waitGone('tv-itch-page');
    await $(testId('tv-welcome-stores')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await waitText('tv-welcome-row-itch-pill', 'Connected');
  });
});
