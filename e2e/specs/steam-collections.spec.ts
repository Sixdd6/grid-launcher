import { readFileSync } from 'node:fs';
import { configPath, TRANSITION_TIMEOUT } from '../helpers/env.js';
import { waitText } from '../helpers/itch.js';
import {
  breakSteamCollections,
  closeWithEscape,
  installSteamCollections,
  openSteam,
  startApp,
  STEAM_COLLECTIONS,
  steamTitles,
  testId,
  waitArgv,
} from '../helpers/steam.js';
import { ensureSteamKey } from '../helpers/steamSetup.js';
import { waitForToast } from '../helpers/toasts.js';

/**
 * Stage `steam-collections` (GameStores README § Collections: Steam and GOG;
 * prototype `store_col.js`), on the Steam harness seeded connected as
 * SamPlays. The fake Steam root starts with no `userdata/` folder for the
 * account: Collections says "Sign in to Steam on this computer" and the rail
 * shows "!". With the fixture's collections file in place
 * (helpers/steam.ts `installSteamCollections`): Favorites (star) first, then
 * Couch co-op, Emulators and the dynamic Installed now (funnel) A-Z, then a
 * hairline and Hidden games (eye-off) holding Signal Lost, which leaves
 * Available, All games and the search and puts "1 hidden" in Available's
 * header. A collection shows the store's own cards in its order, its "not
 * shown" chip and the dynamic one's chip and line; the fold is remembered;
 * Open Steam runs the client with steam://nav/games; a broken file reads
 * "Couldn't read your Steam collections" until Retry.
 */

const COUNT = (id: string) => `library-rail-count-steam-collection-${id}`;
const ROW = (id: string) => `library-rail-steam-collection-${id}`;
const IDS = { favorite: 'favorite', couch: 'uc-e2eCouch01', emulators: 'srm-e2eEmulators', installed: 'uc-e2eInstalled', hidden: 'hidden' };

/** The nested rows' test ids, in rail order. */
async function nestedRows(): Promise<string[]> {
  return (await $$('[data-testid^="library-rail-steam-collection-"]').map((r) => r.getAttribute('data-testid'))).filter(
    (id): id is string => !!id && !id.endsWith('-fold'),
  );
}

/** Waits until the covers on screen read `titles`, in order. */
async function waitTitles(titles: string[]): Promise<void> {
  let last: string[] = [];
  await browser
    .waitUntil(
      async () => {
        last = await steamTitles();
        return JSON.stringify(last) === JSON.stringify(titles);
      },
      { timeout: TRANSITION_TIMEOUT },
    )
    .catch(() => {
      throw new Error(`the covers never read ${titles.join(', ')} (they read ${last.join(', ')})`);
    });
}

describe('steam-collections', () => {
  before(async () => {
    await startApp();
    await ensureSteamKey();
  });

  it('with no userdata folder for the account: Collections asks to sign in to Steam here, and the rail shows !', async () => {
    await openSteam('available');
    const row = $(testId('library-rail-steam-collections'));
    await row.waitForExist({ timeout: TRANSITION_TIMEOUT });
    // Under Installed and Available.
    const rows = (await $$('[data-testid^="library-rail-store-steam-"], [data-testid="library-rail-steam-collections"]').map((r) =>
      r.getAttribute('data-testid'),
    )) as string[];
    const wanted = ['library-rail-store-steam-installed', 'library-rail-store-steam-available', 'library-rail-steam-collections'];
    expect(rows.filter((id) => wanted.includes(id))).toEqual(wanted);
    await waitText('library-rail-count-steam-collections', '!');
    await expect($(testId('library-rail-steam-collections-fold'))).not.toExist();
    await row.click();
    await waitText('library-title', /^Steam\s*· Collections$/);
    await waitText('library-count', 'Your collections in Steam');
    const panel = $(testId('steam-collections-nosignin'));
    await panel.waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await expect(panel).toHaveText(expect.stringContaining('Sign in to Steam on this computer'));
    await expect(panel).toHaveText(
      expect.stringContaining(
        'GRID reads your collections from Steam’s files on this computer, and SamPlays hasn’t signed in to Steam here yet. Sign in to Steam as SamPlays, then check again.',
      ),
    );
    await expect($(testId('steam-collections-nosignin-refresh'))).toHaveText('Check again');
    await expect($(testId('steam-collections-nosignin-open_store'))).toHaveText('Open Steam');
    await expect($(testId('store-collections-refresh'))).not.toExist();
  });

  it('Check again reads the collections file: the rail’s rows, marks and counts, and the overview’s tiles', async () => {
    installSteamCollections();
    await $(testId('steam-collections-nosignin-refresh')).click();
    await waitText('library-count', '4 collections · 1 hidden game');
    await waitText('library-rail-count-steam-collections', '4');
    expect(await nestedRows()).toEqual(STEAM_COLLECTIONS.order.map((_, i) => ROW(Object.values(IDS)[i])));
    expect(await Promise.all(Object.values(IDS).map(async (id) => (await $(testId(ROW(id))).$('.rail-label').getText()).trim()))).toEqual(
      STEAM_COLLECTIONS.order,
    );
    await waitText(COUNT(IDS.favorite), '2');
    await waitText(COUNT(IDS.couch), '1');
    await waitText(COUNT(IDS.emulators), '1');
    await waitText(COUNT(IDS.installed), '3');
    await waitText(COUNT(IDS.hidden), '1');
    // Favorites' star, the dynamic one's funnel, Hidden games' eye-off; a hairline before Hidden games.
    await expect($(testId(ROW(IDS.favorite))).$('.rail-mark-ic.star')).toExist();
    await expect($(testId(ROW(IDS.installed))).$('.rail-mark-ic')).toHaveAttribute('title', 'Dynamic: Steam fills it from its filters');
    await expect($(testId(ROW(IDS.hidden))).$('.rail-mark-ic')).toHaveAttribute('title', 'Hidden games');
    await expect($('[data-rail-group="steam"] .rail-sep.bare')).toExist();

    await waitText('steam-collection-tile-favorite', /^Favorites\s+2 games · 1 installed$/);
    await waitText(`steam-collection-tile-${IDS.couch}`, /^Couch co-op\s+1 game · 1 installed · 2 not shown$/);
    await waitText(`steam-collection-tile-${IDS.emulators}`, /^Emulators\s+1 game · 1 installed$/);
    await waitText(`steam-collection-tile-${IDS.installed}`, /^Installed now\s+Dynamic\s*·\s*3 games · 3 installed\s+Steam fills it from its filters\.$/);
    await waitText('steam-collection-tile-hidden', /^Hidden games\s+1 game · 0 installed\s+Hidden in Steam\. Shown only here\.$/);
    await expect($(testId('store-collections-refresh'))).toHaveText('Refresh');
    // No Sort and no Select here.
    await expect($(testId('library-sort'))).not.toExist();
    await expect($(testId('library-select'))).not.toExist();
  });

  it('Signal Lost, hidden in Steam, leaves Available, All games and the search; Available’s header says “1 hidden”', async () => {
    await openSteam('available');
    // Signal Lost is hidden: the other three.
    await waitTitles(['Harbor of Bells', 'Quiet Comet', 'Rime Assembly']);
    const chip = $(testId('store-chip-hidden-games'));
    await waitText('store-chip-hidden-games', '1 hidden');
    expect(await chip.getAttribute('title')).toBe('Games you hid in Steam don’t show here. Open Hidden games to see them.');
    await $(testId('library-search')).setValue('Signal');
    await waitText('library-empty', /Signal/);
    await $(testId('library-search')).clearValue();
    // Installed has no hidden game: no chip.
    await openSteam('installed');
    await expect($(testId('store-chip-hidden-games'))).not.toExist();
    await $(testId('library-rail-all')).click();
    await $(testId('library-search')).setValue('Signal Lost');
    await waitText('library-empty', /No games match/);
    await $(testId('library-search')).clearValue();
  });

  it('the chip opens Hidden games: its line on how to unhide, Open Steam, and the game’s Details line', async () => {
    await openSteam('available');
    await $(testId('store-chip-hidden-games')).click();
    await waitText('library-title', /^Hidden games\s*· Steam$/);
    await waitText('library-count', '1 game · 0 installed');
    await waitText(
      'store-collection-desc',
      'Hidden in Steam. They don’t show anywhere else in GRID. To unhide one, use Manage › Remove from Hidden in Steam.',
    );
    await waitTitles(STEAM_COLLECTIONS.hidden);
    await expect($(testId(ROW(IDS.hidden)))).toHaveAttribute('aria-current', 'page');
    await $(testId('store-collection-open-store')).click();
    await waitArgv(/steam:\/\/nav\/games$/);
    await waitForToast('Opens Steam’s Library');

    const card = (await $$('[data-testid^="library-store-card-steam-"]'))[0];
    await card.click();
    await $(testId('store-details')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await waitText('store-detail-hidden', 'Hidden in Steam · shows only in Collections › Hidden games');
    await closeWithEscape();
  });

  it('a collection: the store’s cards in its order, “2 not shown”, and the dynamic one’s chip and line', async () => {
    await $(testId(ROW(IDS.favorite))).click();
    await waitText('library-title', /^Favorites\s*· Steam collection$/);
    await waitText('library-count', '2 games · 1 installed');
    await waitTitles(STEAM_COLLECTIONS.favorites);
    // Installed: Play; not installed: Install in Steam.
    const labels: string[] = [];
    for (const c of await $$('[data-testid^="library-store-card-steam-"]')) {
      await c.moveTo();
      labels.push((await c.$('[data-testid^="card-primary-"]').getText()).trim());
    }
    expect(labels).toEqual(['Install in Steam', 'Play']);

    await $(testId(ROW(IDS.couch))).click();
    await waitText('library-title', /^Couch co-op\s*· Steam collection$/);
    await waitText('store-collection-not-shown', '2 not shown');
    expect(await $(testId('store-collection-not-shown')).getAttribute('title')).toBe(
      'Non-Steam shortcuts (like the ones Steam ROM Manager adds), apps that aren’t games you own and hidden games don’t show. GRID lists only Steam games you own here.',
    );
    await waitTitles(STEAM_COLLECTIONS.couch);
    await $(testId('library-search')).setValue('zzz');
    await waitText('library-empty', 'No games in Couch co-op match “zzz”');
    await $(testId('library-search')).clearValue();

    await $(testId(ROW(IDS.installed))).click();
    await waitText('library-title', /^Installed now\s*· Steam collection$/);
    await waitText('store-collection-dynamic', 'Dynamic');
    await waitText('store-collection-desc', 'Steam fills this collection from its filters. Change them in Steam.');
    await waitTitles(STEAM_COLLECTIONS.installedNow);
  });

  it('the fold: folded, Collections holds the open collection; the fold is remembered', async () => {
    await $(testId('library-rail-steam-collections-fold')).click();
    await expect($(testId(ROW(IDS.installed)))).not.toExist();
    const holds = async () =>
      (await browser.execute(
        () => document.querySelector('[data-testid="library-rail-steam-collections"]')?.closest('.fold-row')?.getAttribute('title') ?? '',
      )) as string;
    await browser.waitUntil(async () => (await holds()) === 'Showing Collections › Installed now', {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'the folded Collections row never held Installed now',
    });
    await waitText('library-title', /^Installed now/);
    await browser.waitUntil(async () => /^rail_closed = .*"steam:collections"/m.test(readFileSync(configPath(), 'utf-8')), {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'rail_closed never held steam:collections',
    });
    // The name opens the overview and the list.
    await $(testId('library-rail-steam-collections')).click();
    await waitText('library-title', /^Steam\s*· Collections$/);
    await $(testId(ROW(IDS.favorite))).waitForExist({ timeout: TRANSITION_TIMEOUT });
  });

  it('a broken collections file: “Couldn’t read your Steam collections” and !, then Retry', async () => {
    breakSteamCollections();
    // The overview's Refresh shows the read (a collection's keeps the list on screen).
    await $(testId('library-rail-steam-collections')).click();
    await waitText('library-title', /^Steam\s*· Collections$/);
    await $(testId('store-collections-refresh')).click();
    const failed = $(testId('steam-collections-failed'));
    await failed.waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await expect(failed).toHaveText(expect.stringContaining('Couldn’t read your Steam collections'));
    await expect(failed).toHaveText(
      expect.stringContaining('GRID couldn’t read Steam’s collections file on this computer. Steam may be saving it right now. Try again in a moment.'),
    );
    await waitText('library-rail-count-steam-collections', '!');
    installSteamCollections();
    await $(testId('steam-collections-failed-retry')).click();
    await waitText('library-count', '4 collections · 1 hidden game');
    await waitText('library-rail-count-steam-collections', '4');
  });
});
