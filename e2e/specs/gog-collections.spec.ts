import { TRANSITION_TIMEOUT } from '../helpers/env.js';
import { connectRomm, openGog, testId } from '../helpers/gog.js';
import { gogControl } from '../helpers/gogLogin.js';
import { openedUrls, waitText } from '../helpers/itch.js';
import { waitForToast } from '../helpers/toasts.js';

/**
 * Stage `gog-collections` (GameStores README § Collections: Steam and GOG;
 * prototype `store_col.js`), on the GOG harness seeded signed in with Ashen
 * Tide and Grey Meridian installed. The mock's tags (fixtures-gog): Weekend
 * (Ashen Tide, Lanternfall), backlog (Lanternfall, Grey Meridian), Finished
 * (none). Collections under Available with the tags A-Z as GOG.com spells
 * them; the overview's tiles, count and GOG Galaxy line; a tag's games (the
 * store's cards, no Sort or Select) and an empty one. Lanternfall hidden on
 * GOG.com and Refresh: Hidden games after a hairline, "1 not shown" in its
 * tags, gone from Available and the search, the "1 hidden" chip, Details'
 * line and Open GOG.com. It leaves getFilteredProducts broken for
 * `gog-collections-fail`.
 */

const LANTERNFALL = '1453375253';
const TAGS = { backlog: '4112', finished: '4113', weekend: '4111' };
const ROW = (id: string) => `library-rail-gog-collection-${id}`;
const COUNT = (id: string) => `library-rail-count-gog-collection-${id}`;

/** The GOG covers' titles on screen, in grid order. */
async function gogTitles(): Promise<string[]> {
  const out: string[] = [];
  for (const card of await $$('[data-testid^="library-store-card-gog-"]')) out.push((await card.$('.label').getText()).trim());
  return out;
}

async function waitTitles(titles: string[]): Promise<void> {
  let last: string[] = [];
  await browser
    .waitUntil(
      async () => {
        last = await gogTitles();
        return JSON.stringify(last) === JSON.stringify(titles);
      },
      { timeout: TRANSITION_TIMEOUT },
    )
    .catch(() => {
      throw new Error(`the covers never read ${titles.join(', ')} (they read ${last.join(', ')})`);
    });
}

describe('gog-collections', () => {
  before(async () => {
    await connectRomm();
  });

  after(async () => {
    await gogControl(`unhide/${LANTERNFALL}`);
    // gog-collections-fail starts with no tag list GRID can read.
    await gogControl('tags-broken');
  });

  it('Collections under Available: the tags A-Z as GOG.com spells them, with counts', async () => {
    await openGog('available');
    const row = $(testId('library-rail-gog-collections'));
    await row.waitForExist({ timeout: TRANSITION_TIMEOUT });
    await waitText('library-rail-count-gog-collections', '3', 20_000);
    const nested = (await $$('[data-testid^="library-rail-gog-collection-"]').map((r) => r.getAttribute('data-testid'))) as string[];
    expect(nested.filter((id) => !id.endsWith('-fold'))).toEqual([ROW(TAGS.backlog), ROW(TAGS.finished), ROW(TAGS.weekend)]);
    await waitText(COUNT(TAGS.backlog), '2');
    await waitText(COUNT(TAGS.finished), '0');
    await waitText(COUNT(TAGS.weekend), '2');
    // Nothing hidden yet: no Hidden games row.
    await expect($(testId(ROW('hidden')))).not.toExist();
  });

  it('the overview: the tiles, the count with its updated time, and the GOG Galaxy line', async () => {
    await $(testId('library-rail-gog-collections')).click();
    await waitText('library-title', /^GOG\s*· Collections$/);
    await waitText('library-count', /^3 collections · updated /);
    await waitText(`gog-collection-tile-${TAGS.backlog}`, /^backlog\s+2 games · 1 installed$/);
    await waitText(`gog-collection-tile-${TAGS.finished}`, /Finished\s+No games$/);
    await waitText(`gog-collection-tile-${TAGS.weekend}`, /^Weekend\s+2 games · 1 installed$/);
    await waitText('gog-collections-galaxy', 'GRID shows the tags you set on GOG.com. GOG Galaxy’s tags stay in the Galaxy app.');
    await $(testId('library-search')).setValue('zzz');
    await waitText('library-empty', 'No collections match “zzz”');
    await $(testId('library-search')).clearValue();
  });

  it('a tag: the store’s cards, “GOG tag”, no Sort or Select; an empty one says how to tag', async () => {
    await $(testId(`gog-collection-tile-${TAGS.weekend}`)).click();
    await waitText('library-title', /^Weekend\s*· GOG tag$/);
    await waitText('library-count', /^2 games · 1 installed · updated /);
    await waitTitles(['Ashen Tide', 'Lanternfall']);
    await expect($(testId('library-sort'))).not.toExist();
    await expect($(testId('library-select'))).not.toExist();
    await $(testId(ROW(TAGS.finished))).click();
    const empty = $(testId('gog-collection-empty'));
    await empty.waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await expect(empty).toHaveText(expect.stringContaining('Finished is empty'));
    await expect(empty).toHaveText(expect.stringContaining('Tag games with it in your GOG.com library. They show here after a refresh.'));
  });

  it('Lanternfall hidden on GOG.com: after Refresh it shows only in Hidden games', async () => {
    await gogControl(`hide/${LANTERNFALL}`);
    await $(testId('library-rail-gog-collections')).click();
    await $(testId('store-collections-refresh')).click();
    await waitText('library-count', /^3 collections · 1 hidden game · updated /, 20_000);
    await waitText('gog-collection-tile-hidden', /^Hidden games\s+1 game · 0 installed\s+Hidden on GOG\.com\. Shown only here\.$/);
    await waitText(`gog-collection-tile-${TAGS.backlog}`, /^backlog\s+1 game · 1 installed · 1 not shown$/);
    await waitText(COUNT(TAGS.weekend), '1');
    await waitText(COUNT('hidden'), '1');
    await expect($('[data-rail-group="gog"] .rail-sep.bare')).toExist();
    // The Collections count leaves Hidden games out.
    await waitText('library-rail-count-gog-collections', '3');
  });

  it('it leaves Available and its search; the “1 hidden” chip opens Hidden games', async () => {
    await openGog('available');
    await waitText('store-chip-hidden-games', '1 hidden');
    expect(await $(testId('store-chip-hidden-games')).getAttribute('title')).toBe(
      'Games you hid on GOG.com don’t show here. Open Hidden games to see them.',
    );
    expect(await gogTitles()).not.toContain('Lanternfall');
    await $(testId('store-chip-hidden-games')).click();
    await waitText('library-title', /^Hidden games\s*· GOG$/);
    await waitText(
      'store-collection-desc',
      'Hidden on GOG.com. They don’t show anywhere else in GRID. To unhide one, use Unhide on the game in your GOG.com library.',
    );
    await waitTitles(['Lanternfall']);
    await $(testId('library-search')).setValue('zzz');
    await waitText('library-empty', 'No hidden games match “zzz”');
    await $(testId('library-search')).clearValue();
  });

  it('Open GOG.com opens the GOG.com library; Details says where the game shows', async () => {
    const before = openedUrls().length;
    await $(testId('store-collection-open-store')).click();
    await browser.waitUntil(async () => openedUrls().length > before, { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'GOG.com never opened' });
    expect(openedUrls()[before]).toBe('https://www.gog.com/account');
    await waitForToast('Opens your library on GOG.com in your browser');
    await (await $$('[data-testid^="library-store-card-gog-"]'))[0].click();
    await $(testId('store-details')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await waitText('store-detail-hidden', 'Hidden on GOG.com · shows only in Collections › Hidden games');
    await browser.keys('Escape');
  });
});
