import { TRANSITION_TIMEOUT } from '../helpers/env.js';
import { connectRomm, openGog, testId } from '../helpers/gog.js';
import { gogControl } from '../helpers/gogLogin.js';
import { waitText } from '../helpers/itch.js';

/**
 * Stage `gog-collections`, its second spec (GameStores README § Collections:
 * Steam and GOG, "Couldn't load your collections"): a fresh profile while the
 * mock's getFilteredProducts answers a page instead of the tag list (left so
 * by `gog-collections`), so GRID has no tag list cached. Collections shows
 * "!" in the rail and the red Couldn't load panel with Retry; once the mock
 * answers again, Retry refreshes GOG and the tiles come back.
 */
describe('gog-collections-fail', () => {
  before(async () => {
    await connectRomm();
  });

  after(async () => {
    await gogControl('tags-fixed');
  });

  it('no tag list: “Couldn’t load your collections” and the rail’s !', async () => {
    await openGog('available');
    const row = $(testId('library-rail-gog-collections'));
    await row.waitForExist({ timeout: TRANSITION_TIMEOUT });
    await waitText('library-rail-count-gog-collections', '!', 20_000);
    await row.click();
    await waitText('library-title', /^GOG\s*· Collections$/);
    await waitText('library-count', 'Your collections on GOG.com');
    const failed = $(testId('gog-collections-failed'));
    await failed.waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await expect(failed).toHaveText(expect.stringContaining('Couldn’t load your collections'));
    await expect(failed).toHaveText(expect.stringContaining('GRID couldn’t reach GOG.com. Check your connection and try again.'));
    await expect($(testId('store-collections-refresh'))).not.toExist();
  });

  it('Retry once GOG answers: the tiles', async () => {
    await gogControl('tags-fixed');
    await $(testId('gog-collections-failed-retry')).click();
    await waitText('library-count', /^3 collections · updated /, 20_000);
    await waitText('library-rail-count-gog-collections', '3');
    await expect($(testId('gog-collection-tile-4112'))).toExist();
  });
});
