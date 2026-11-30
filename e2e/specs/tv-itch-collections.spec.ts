import { TRANSITION_TIMEOUT } from '../helpers/env.js';
import { COLS, FAKE_STORE_TOKEN, followAuthorize, ITCH, openedUrls, waitOpenedUrl } from '../helpers/itch.js';
import { connectPad, focused, hints, key, press, XBOX_PAD } from '../helpers/tv.js';
import { captureErrors, pageErrors, testId, text, typeKeys, waitGone, waitOskClosed, waitText } from '../helpers/tvDetails.js';
import { focusOn, pageRow, tap, tapK, waitNotice } from '../helpers/tvBackups.js';

/**
 * Types `s` on the physical keyboard into the masked on-screen keyboard,
 * once it has taken focus, and waits until it shows one dot per character.
 */
async function typeInOsk(s: string): Promise<void> {
  await $(testId('tv-osk')).waitForExist({ timeout: TRANSITION_TIMEOUT });
  await browser.waitUntil(async () => /^k/.test((await focused()) ?? ''), { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'the keyboard never took focus' });
  await typeKeys(s);
  await browser.waitUntil(async () => ((await text('tv-osk')).match(/•/g) ?? []).length === s.length, {
    timeout: TRANSITION_TIMEOUT,
    timeoutMsg: `the keyboard never held all ${s.length} characters`,
  });
}

/** The nested collection rows under Collections in the rail, in order. */
async function nestedRows(): Promise<string[]> {
  return (await browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid^="tv-lib-rail-itch-collection-"]')).map((r) => r.getAttribute('data-testid') ?? ''),
  )) as string[];
}

/** The cover tag of the collection cover for itch.io game `id`, or '' without one. */
async function coverTag(id: number): Promise<string> {
  return (await browser.execute(
    (sel: string) => document.querySelector(`${sel} [data-testid="tv-store-cover-tag"]`)?.textContent?.trim() ?? '',
    testId(`tv-itch-col-cover-${id}`),
  )) as string;
}

const COLLECTIONS_ROW = testId('tv-lib-rail-itch-collections');

/**
 * Stage `tv-itch-collections` (TVItchStore README § Collections), TV mode
 * on the itch harness (seed/itch-seed.mjs: past the welcome, itch.io not
 * connected). After a browser sign-in, the itch.io folder's Collections row
 * has no count and shows the "Collections need an API key" note, whose Use
 * an API key opens the itch.io API key page; the key accepted ("itch.io
 * now uses your API key"), the overview lists the two collections' tiles
 * and the rail nests them; A opens and closes the list; Cozy picks shows
 * its count, "1 not shown" and the LT chip; LT shows Glass Harbor (NOT
 * OWNED) with its card; A on it opens its itch.io page.
 */
describe('tv-itch-collections: itch.io collections in TV mode', () => {
  before(async () => {
    await $(testId('tv-shell')).waitForExist({ timeout: 20_000, timeoutMsg: 'TV mode never opened' });
    await captureErrors();
    await connectPad(XBOX_PAD);
  });

  after(async () => {
    expect(await pageErrors()).toEqual([]);
  });

  it('a browser sign-in: the itch.io page offers Use an API key for collections', async () => {
    await tap(testId('tv-tab-settings'));
    await tap(testId('tv-set-rail-stores'));
    await waitText('tv-pane-title', 'Game stores');
    await tap(testId('tv-stores-row-itch'));
    await $(testId('tv-itch-page')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await waitText('tv-rows-main', 'Sign in with itch.io');
    const before = openedUrls().length;
    await key('m');
    await $(testId('tv-itch-wait')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await followAuthorize(await waitOpenedUrl(before));
    await waitGone('tv-itch-wait');
    await waitNotice(`Connected to itch.io as ${ITCH.account}`, 15_000);
    await waitText('tv-rows-sub', `Signed in as ${ITCH.account}`);
    expect(await pageRow('switchkey')).toMatchObject({
      label: 'Use an API key',
      sub: 'Collections need an API key. Your games and installs stay as they are.',
    });
    await key('Escape');
    await waitGone('tv-itch-page');
  });

  it('Library › itch.io › Collections: no count, no nested rows, and the API key note', async () => {
    await tap(testId('tv-tab-library'));
    await focusOn(COLLECTIONS_ROW);
    await waitText('tv-lib-name', /^itch\.io\s*· Collections$/);
    expect(await $(testId('tv-lib-rail-count-itch-collections')).isExisting()).toBe(false);
    expect(await nestedRows()).toEqual([]);
    await waitText('tv-lib-count', 'Your collections on itch.io');
    await $(testId('itch-collections-needs-key')).waitForExist({ timeout: 15_000 });
    expect(await text('itch-collections-needs-key')).toContain('Collections need an API key');
    expect(await text('itch-collections-needs-key')).toContain('you type it with the on-screen keyboard');
    expect(await text('itch-collections-needs-key')).not.toMatch(/desktop mode/i);
    expect(await text('tv-itch-cols-use_key')).toBe('Use an API key');
    // No LT or Y on the overview.
    expect((await hints()).join('|')).not.toMatch(/^LT |\|LT /);
  });

  it('Use an API key opens the itch.io API key page; the key accepted, it closes back on Collections', async () => {
    await tap(testId('tv-itch-cols-use_key'));
    await $(testId('tv-itch-key')).waitForExist({ timeout: TRANSITION_TIMEOUT, timeoutMsg: 'the API key page never opened' });
    await waitText('tv-rows-title', 'itch.io API key');
    await tap(testId('tv-pr-key'));
    await typeInOsk(FAKE_STORE_TOKEN);
    await key('Enter');
    await waitOskClosed();
    await key('m');
    await waitNotice('itch.io now uses your API key | Your collections show in the Library.', 15_000);
    await waitGone('tv-itch-key');
    await waitText('tv-lib-name', /^itch\.io\s*· Collections$/);
  });

  it('the overview: two tiles with their lines; the rail counts them and nests them alphabetically', async () => {
    await waitText('tv-lib-count', /^2 collections · updated /);
    await waitText('tv-lib-rail-count-itch-collections', '2');
    await waitText(`tv-itch-collection-tile-${COLS.cozy.id}`, /Cozy picks[\s\S]*3 games · 1 you don’t own · 1 not shown/);
    await waitText(`tv-itch-collection-tile-${COLS.someday.id}`, /Someday[\s\S]*1 game · 1 you don’t own/);
    await browser.waitUntil(async () => (await nestedRows()).length === 2, { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'the collections never nested' });
    expect(await nestedRows()).toEqual([`tv-lib-rail-itch-collection-${COLS.cozy.id}`, `tv-lib-rail-itch-collection-${COLS.someday.id}`]);
    await waitText(`tv-lib-rail-count-itch-collection-${COLS.cozy.id}`, '3');
  });

  it('A on Collections closes and opens the nested list', async () => {
    await focusOn(COLLECTIONS_ROW);
    await key('Enter');
    await browser.waitUntil(async () => (await nestedRows()).length === 0, { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'A never closed the list' });
    await key('Enter');
    await browser.waitUntil(async () => (await nestedRows()).length === 2, { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'A never opened the list' });
  });

  it('a tile opens Cozy picks: its count, “1 not shown”, the LT chip Hidden, Paper Kite FREE', async () => {
    await tapK(`tc-${COLS.cozy.id}`);
    await waitText('tv-lib-name', /^Cozy picks\s*· itch\.io collection$/);
    await waitText('tv-lib-count', /^3 games you can install · updated /);
    await waitText('tv-itch-col-hidden', '1 not shown');
    await waitText('tv-itch-col-unowned', /Games you don’t own: Hidden$/);
    await $(testId('tv-itch-col-cover-71011')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    expect(await coverTag(71011)).toBe('FREE');
    expect(await $(testId('tv-itch-col-cover-71012')).isExisting()).toBe(false);
    await browser.waitUntil(async () => (await hints()).includes('LT Show games you don’t own'), {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'the hint bar never offered LT Show games you don’t own',
    });
  });

  it('LT shows games you don’t own: its card, the chip Shown, Glass Harbor NOT OWNED', async () => {
    await press('left_trigger');
    await waitNotice('Showing games you don’t own');
    await waitText('tv-itch-col-unowned', /Games you don’t own: Shown$/);
    await waitText('tv-lib-count', /^4 games · 1 you don’t own · updated /);
    await $(testId('tv-itch-col-cover-71012')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    expect(await coverTag(71012)).toBe('NOT OWNED');
    await waitText(`tv-lib-rail-count-itch-collection-${COLS.cozy.id}`, '4');
    expect(await hints()).toContain('LT Hide games you don’t own');
  });

  it('A on the NOT OWNED cover opens Glass Harbor’s page in the browser, over TV mode', async () => {
    const before = openedUrls().length;
    await focusOn(testId('tv-itch-col-cover-71012'));
    expect(await hints()).toContain('A Buy on itch.io');
    await key('Enter');
    await waitNotice('Opening Glass Harbor on itch.io in the browser… | It opens over TV mode.');
    await browser.waitUntil(async () => openedUrls().length > before, { timeout: TRANSITION_TIMEOUT, timeoutMsg: 'A never opened a page' });
    expect(openedUrls()[before]).toBe(COLS.glassHarborUrl);
    // No game page for a game you don't own.
    expect(await $(testId('tv-store-details')).isExisting()).toBe(false);
  });
});
