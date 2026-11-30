import { TRANSITION_TIMEOUT } from '../helpers/env.js';
import { breakSteamCollections, installSteamCollections, waitArgv } from '../helpers/steam.js';
import { ensureSteamKey } from '../helpers/steamSetup.js';
import { connectPad, hints, key, XBOX_PAD } from '../helpers/tv.js';
import { captureErrors, pageErrors, testId, text, waitText } from '../helpers/tvDetails.js';
import { focusOn, tap, tapK, waitNotice } from '../helpers/tvBackups.js';

const COLLECTIONS_ROW = testId('tv-lib-rail-steam-collections');
const IDS = { favorite: 'favorite', couch: 'uc-e2eCouch01', emulators: 'srm-e2eEmulators', installed: 'uc-e2eInstalled', hidden: 'hidden' };

/** The rows nested under Steam's Collections in the rail, in order. */
async function nestedRows(): Promise<string[]> {
  return (await browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid^="tv-lib-rail-steam-collection-"]')).map((r) => r.getAttribute('data-testid') ?? ''),
  )) as string[];
}

/** The store's covers in the open collection, by Steam app id. */
async function coverIds(): Promise<string[]> {
  return (await browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid^="tv-store-col-cover-"]')).map((c) => (c.getAttribute('data-testid') ?? '').replace('tv-store-col-cover-', '')),
  )) as string[];
}

/**
 * Stage `tv-steam-collections` (TVStores README § Collections: Steam and
 * GOG; prototype `tvstore_col.js`), TV mode on the Steam harness seeded
 * connected as SamPlays, the key saved by the spec. No userdata folder yet:
 * the Steam folder's Collections row shows "!" and "Sign in to Steam on this
 * PC". With the fixture's collections file and Check again: the rail nests
 * Favorites, Couch co-op, Emulators, Installed now and, after a hairline,
 * Hidden games; the overview's tiles; A on Collections closes and opens the
 * list; a tile opens Couch co-op (its covers, "2 not shown", Y Search);
 * Available's "1 hidden" chip opens Hidden games (its line, Open Steam over
 * TV mode); a broken file reads "Couldn't read your Steam collections" with
 * Retry.
 */
describe('tv-steam-collections: Steam collections in TV mode', () => {
  before(async () => {
    await $(testId('tv-shell')).waitForExist({ timeout: 20_000, timeoutMsg: 'TV mode never opened' });
    await captureErrors();
    await connectPad(XBOX_PAD);
    await ensureSteamKey();
  });

  after(async () => {
    expect(await pageErrors()).toEqual([]);
  });

  it('no userdata folder: Collections shows ! and “Sign in to Steam on this PC”', async () => {
    await tap(testId('tv-tab-library'));
    await focusOn(COLLECTIONS_ROW);
    await waitText('tv-lib-rail-count-steam-collections', '!');
    await waitText('tv-lib-name', /^S?Steam\s*· Collections$/);
    await waitText('tv-lib-count', 'Your collections in Steam');
    await $(testId('tv-steam-collections-nosignin')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    expect(await text('tv-steam-collections-nosignin')).toContain('Sign in to Steam on this PC');
    expect(await text('tv-steam-collections-nosignin')).toContain('then press Check again.');
    expect(await text('tv-steam-collections-nosignin')).not.toMatch(/desktop mode/i);
    expect(await text('tv-store-cols-panel-refresh')).toBe('Check again');
    expect(await text('tv-store-cols-panel-open_store')).toBe('Open Steam');
    expect(await nestedRows()).toEqual([]);
  });

  it('Check again reads the file: the overview’s tiles, and the rail nests the collections with Hidden games last', async () => {
    installSteamCollections();
    await tap(testId('tv-store-cols-panel-refresh'));
    await waitText('tv-lib-count', '4 collections · 1 hidden game');
    await waitText('tv-lib-rail-count-steam-collections', '4');
    await browser.waitUntil(async () => (await nestedRows()).length === 5, { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'the collections never nested' });
    expect(await nestedRows()).toEqual(Object.values(IDS).map((id) => `tv-lib-rail-steam-collection-${id}`));
    await waitText(`tv-lib-rail-count-steam-collection-${IDS.couch}`, '1');
    expect(await $(`${testId(`tv-lib-rail-steam-collection-${IDS.hidden}`)}`).isExisting()).toBe(true);
    expect(await $('[data-grp="steam"] .tsc-sep').isExisting()).toBe(true);
    await waitText('tv-steam-collection-tile-favorite', /^Favorites\s*2 games · 1 installed$/);
    await waitText(`tv-steam-collection-tile-${IDS.couch}`, /^Couch co-op\s*1 game · 1 installed · 2 not shown$/);
    await waitText(`tv-steam-collection-tile-${IDS.installed}`, /^Installed now\s*Dynamic\s*·\s*3 games · 3 installed\s*Steam fills it from its filters\.$/);
    await waitText('tv-steam-collection-tile-hidden', /^Hidden games\s*1 game · 0 installed\s*Hidden in Steam\. Shown only here\.$/);
    // No Y, LT or RT on the overview.
    expect((await hints()).some((h) => /^(Y|LT|RT) /.test(h))).toBe(false);
  });

  it('A on Collections closes and opens the nested list', async () => {
    await focusOn(COLLECTIONS_ROW);
    expect(await hints()).toContain('A Close');
    await key('Enter');
    await browser.waitUntil(async () => (await nestedRows()).length === 0, { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'A never closed the list' });
    await key('Enter');
    await browser.waitUntil(async () => (await nestedRows()).length === 5, { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'A never opened the list' });
  });

  it('a tile opens Couch co-op: its covers, “2 not shown”, and Y Search', async () => {
    await tapK(`tsc-store:steam:collection:${IDS.couch}`);
    await waitText('tv-lib-name', /^Couch co-op\s*· Steam collection$/);
    await waitText('tv-lib-count', '1 game · 1 installed');
    await waitText('tv-store-collection-not-shown', '2 not shown');
    await browser.waitUntil(async () => (await coverIds()).length === 1, { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'Couch co-op never showed its cover' });
    expect(await coverIds()).toEqual(['3000020']);
    await browser.waitUntil(async () => (await hints()).includes('Y Search'), { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'no Y Search in a collection' });
    expect((await hints()).some((h) => /^(LT|RT) /.test(h))).toBe(false);
  });

  it('Available’s “1 hidden” chip opens Hidden games: its line and Open Steam over TV mode', async () => {
    await focusOn(testId('tv-lib-rail-store-steam-available'));
    await waitText('tv-store-chip-hidden-games', '1 hidden');
    await tap(testId('tv-store-chip-hidden-games'));
    await waitText('tv-lib-name', /^Hidden games\s*· Steam$/);
    await waitText(
      'tv-store-collection-desc',
      'Hidden in Steam. They don’t show anywhere else in GRID. To unhide one, use Manage › Remove from Hidden in Steam.',
    );
    await browser.waitUntil(async () => (await coverIds()).join() === '3000070', { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'Hidden games never showed Signal Lost' });
    await tap(testId('tv-store-collection-open-store'));
    await waitNotice('Opening Steam… | It opens over TV mode.');
    await waitArgv(/steam:\/\/nav\/games$/);
  });

  it('a broken collections file: “Couldn’t read your Steam collections” and Retry', async () => {
    breakSteamCollections();
    await focusOn(COLLECTIONS_ROW);
    await waitText('tv-lib-name', /^S?Steam\s*· Collections$/);
    await tap(testId('tv-store-cols-refresh'));
    await $(testId('tv-steam-collections-failed')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    expect(await text('tv-steam-collections-failed')).toContain('GRID couldn’t read Steam’s collections file on this PC.');
    await waitText('tv-lib-rail-count-steam-collections', '!');
    installSteamCollections();
    await tap(testId('tv-store-cols-panel-retry'));
    await waitText('tv-lib-count', '4 collections · 1 hidden game');
  });
});
