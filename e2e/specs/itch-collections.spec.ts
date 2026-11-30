import { TRANSITION_TIMEOUT } from '../helpers/env.js';
import {
  COLS,
  confirmInstall,
  coverTags,
  FAKE_STORE_TOKEN,
  ITCH,
  itchCard,
  LOGIN_TIMEOUT,
  openedUrls,
  openItch,
  openItchCard,
  openItchCollections,
  signInWithBrowser,
  startApp,
  testId,
  waitItchTitles,
  waitPill,
  waitText,
} from '../helpers/itch.js';
import { waitForToast } from '../helpers/toasts.js';

/** The longest an install of a fake upload takes (five 150 ms steps). */
const ITCH_INSTALL_TIMEOUT = 30_000;

/** Clicks the visible notification's action button (`label`). */
async function clickToastAction(label: string): Promise<void> {
  let target: WebdriverIO.Element | null = null;
  await browser.waitUntil(
    async () => {
      for (const b of await $$(testId('toast-action'))) {
        if ((await b.getText().catch(() => '')).trim() === label) {
          target = b;
          return true;
        }
      }
      return false;
    },
    { timeout: TRANSITION_TIMEOUT, timeoutMsg: `no notification with ${label}` },
  );
  await (target as unknown as WebdriverIO.Element).click();
}

/**
 * Stage `itch-collections` (ItchStore README § Collections;
 * docs/stores-itch-plan.md "Collections contract"), against the fake
 * butler's collections (fixtures-itch/library.json: Cozy picks holds the
 * owned paid Lantern Drift, the free Paper Kite, the paid unowned Glass
 * Harbor, the HTML5 Cloud Garden that GRID hides and the owned tool Tin
 * Lighthouse; Someday holds Glass Harbor and Moss Courier). A browser
 * sign-in shows the "Collections need an API key" note; Use an API key
 * opens the key form in the itch.io card; the key is accepted ("itch.io now
 * uses your API key" · Show collections); the overview's tiles; Cozy picks'
 * counts and "1 not shown"; Show games you don't own adds Glass Harbor
 * (NOT OWNED, Buy on itch.io opens its page); the free Paper Kite installs
 * through the Build picker and joins itch.io › Installed. The switch stays
 * on for `itch-collections-restart`.
 */
describe('itch-collections', () => {
  before(async () => {
    await startApp();
    await openItchCard();
  });

  it('a browser sign-in: Collections shows in the rail without a count, and the overview is the API key note', async () => {
    await signInWithBrowser();
    await waitPill('Connected');
    await waitText('itch-signed-in-with', ITCH.signedInBrowser);
    await waitText('store-card-owned-itch', /^4 · 0 installed · updated /, LOGIN_TIMEOUT);
    // The card offers the switch in its "Signed in with" row.
    await expect($(testId('itch-switch-key'))).toHaveText('Use an API key');

    await openItchCollections();
    await expect($(testId('library-rail-count-itch-collections'))).not.toExist();
    await expect($(testId('library-rail-itch-collections-fold'))).not.toExist();
    await expect($(testId(`library-rail-itch-collection-${COLS.cozy.id}`))).not.toExist();
    await waitText('library-count', 'Your collections on itch.io');
    const note = $(testId('itch-collections-needs-key'));
    await note.waitForDisplayed({ timeout: LOGIN_TIMEOUT });
    await expect(note).toHaveText(expect.stringContaining('Collections need an API key'));
    await expect(note).toHaveText(
      expect.stringContaining(
        'You signed in to itch.io in your browser, and itch.io shares collections only with an API key. Switch to an API key to see your collections here. Your games and installs stay as they are.',
      ),
    );
    await expect($(testId('itch-collections-needs-key-use_key'))).toHaveText('Use an API key');
    await expect($(testId('itch-collections-refresh'))).not.toExist();
  });

  it('Use an API key opens the itch.io card with the key form in place: the collections line and Cancel', async () => {
    await $(testId('itch-collections-needs-key-use_key')).click();
    await $(testId('store-card-itch')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await $(testId('itch-key-form')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await expect($(testId('itch-key-collections'))).toHaveText(
      'With an API key, GRID can show your itch.io collections. Your games and installs stay as they are.',
    );
    await expect($(testId('itch-key-cancel'))).toHaveText('Cancel');
    await expect($(testId('itch-key-browser'))).not.toExist();
    // The connected rows stay under the form.
    await expect($(testId('store-card-pill-itch'))).toHaveText('Connected');
    await expect($(testId('itch-switch-key'))).not.toExist();
  });

  it('the key is accepted: Signed in with an API key, and “itch.io now uses your API key” · Show collections', async () => {
    const field = $(testId('itch-key-field'));
    await field.setValue(FAKE_STORE_TOKEN);
    await $(testId('itch-key-connect')).waitForEnabled({ timeout: TRANSITION_TIMEOUT });
    await $(testId('itch-key-connect')).click();
    await waitText('itch-signed-in-with', ITCH.signedInKey, LOGIN_TIMEOUT);
    await expect($(testId('itch-key-form'))).not.toExist();
    await expect($(testId('itch-switch-key'))).not.toExist();
    await waitForToast('itch.io now uses your API key', { timeout: LOGIN_TIMEOUT });
    await clickToastAction('Show collections');
    await waitText('library-title', /^itch\.io\s*· Collections$/);
  });

  it('the overview: the two collections’ tiles, the rail’s counts, alphabetical nested rows', async () => {
    await waitText('library-count', /^2 collections · updated /, LOGIN_TIMEOUT);
    await waitText('library-rail-count-itch-collections', '2');
    await waitText(`itch-collection-tile-${COLS.cozy.id}`, /Cozy picks[\s\S]*3 games · 1 you don’t own · 1 not shown/, LOGIN_TIMEOUT);
    await waitText(`itch-collection-tile-${COLS.someday.id}`, /Someday[\s\S]*1 game · 1 you don’t own$/, LOGIN_TIMEOUT);
    await waitText(`library-rail-count-itch-collection-${COLS.cozy.id}`, '3');
    await waitText(`library-rail-count-itch-collection-${COLS.someday.id}`, '1');
    const nested = (await $$('[data-testid^="library-rail-itch-collection-"]').map((r) => r.getAttribute('data-testid'))) as string[];
    expect(nested).toEqual([`library-rail-itch-collection-${COLS.cozy.id}`, `library-rail-itch-collection-${COLS.someday.id}`]);
    await expect($(testId('itch-collections-refresh'))).toHaveText('Refresh');
    // The switch is a collection's, not the overview's.
    await expect($(testId('itch-show-unowned'))).not.toExist();
  });

  it('Cozy picks: the games you can install, “1 not shown”, the switch off', async () => {
    await $(testId(`itch-collection-tile-${COLS.cozy.id}`)).click();
    await waitText('library-title', /^Cozy picks\s*· itch\.io collection$/);
    await waitText('library-count', /^3 games you can install · updated /, LOGIN_TIMEOUT);
    await waitText('itch-collection-hidden', '1 not shown');
    expect(await $(testId('itch-collection-hidden')).getAttribute('title')).toBe(
      'Browser games (HTML5, Flash), games only for other systems, and assets, books and soundtracks don’t show. GRID lists only games and tools it can install.',
    );
    await expect($(testId('itch-show-unowned'))).not.toBeSelected();
    await waitItchTitles(['Lantern Drift', 'Paper Kite', 'Tin Lighthouse']);
    const { badge } = await itchCard('Paper Kite');
    expect(await coverTags(badge)).toContain('FREE');
    const lantern = await itchCard('Lantern Drift');
    expect(await coverTags(lantern.badge)).toEqual([]);
  });

  it('Show games you don’t own: Glass Harbor shows NOT OWNED, with Buy on itch.io and no Details', async () => {
    await $(testId('itch-show-unowned')).click();
    await expect($(testId('itch-show-unowned'))).toBeSelected();
    await waitText('library-count', /^4 games · 1 you don’t own · updated /);
    await waitText(`library-rail-count-itch-collection-${COLS.cozy.id}`, '4');
    await waitItchTitles(['Glass Harbor', 'Lantern Drift', 'Paper Kite', 'Tin Lighthouse']);
    const { badge } = await itchCard('Glass Harbor');
    expect(await coverTags(badge)).toContain('NOT OWNED');
    await $(testId(`library-store-card-${badge}`)).moveTo();
    await expect($(testId(`card-primary-${badge}`))).toHaveText('Buy on itch.io');
    await expect($(testId(`card-details-${badge}`))).not.toExist();
  });

  it('Buy on itch.io opens Glass Harbor’s page in the browser, with its card', async () => {
    const before = openedUrls().length;
    const { badge } = await itchCard('Glass Harbor');
    await $(testId(`library-store-card-${badge}`)).moveTo();
    await $(testId(`card-primary-${badge}`)).click();
    await waitForToast('Opens Glass Harbor on itch.io in your browser');
    await browser.waitUntil(async () => openedUrls().length > before, {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'Buy on itch.io never opened a page',
    });
    expect(openedUrls()[before]).toBe(COLS.glassHarborUrl);
    // A click on the card itself does nothing: no Details for a game you don't own.
    await $(testId(`library-store-card-${badge}`)).click();
    await expect($(testId('store-details'))).not.toExist();
  });

  it('the free Paper Kite installs through the Build picker without owning it, and joins itch.io › Installed', async () => {
    const { badge } = await itchCard('Paper Kite');
    await $(testId(`library-store-card-${badge}`)).moveTo();
    await expect($(testId(`card-primary-${badge}`))).toHaveText('Install');
    await $(testId(`card-primary-${badge}`)).click();
    await $(testId('store-install-dialog')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await expect($(testId('store-install-dialog'))).toHaveText(expect.stringContaining('paper-kite-linux.zip'));
    await confirmInstall();
    await waitForToast('Paper Kite added to download queue');
    await waitForToast('Paper Kite installed', { timeout: ITCH_INSTALL_TIMEOUT });
    // Installed, it loses FREE.
    // The collection reloads after the install and redraws its cards: a card
    // read mid-redraw is read again.
    const tags = async () => {
      try {
        return await coverTags((await itchCard('Paper Kite')).badge);
      } catch {
        return ['FREE'];
      }
    };
    await browser.waitUntil(async () => !(await tags()).includes('FREE'), {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'Paper Kite still carries FREE after its install',
    });
    await openItch('installed');
    await waitItchTitles(['Paper Kite']);
    await waitText('library-rail-count-store-itch-installed', '1');
  });
});
