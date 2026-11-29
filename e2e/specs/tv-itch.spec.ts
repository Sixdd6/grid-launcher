import net from 'node:net';
import { TRANSITION_TIMEOUT } from '../helpers/env.js';
import { CALLBACK_PORT, FAKE_STORE_TOKEN, followAuthorize, ITCH, ITCH_BAD_KEY, openedUrls, waitOpenedUrl } from '../helpers/itch.js';
import { connectPad, focused, hints, invoke, key, waitFocused, XBOX_PAD } from '../helpers/tv.js';
import { captureErrors, pageErrors, testId, text, typeKeys, waitGone, waitOskClosed, waitText } from '../helpers/tvDetails.js';
import { byK, dlLines, focusOn, pageRow, tap, tapK, waitNotice } from '../helpers/tvBackups.js';

/** The cover's `data-k` in the open grid for the game titled `title`. */
async function coverK(title: string): Promise<string> {
  let k: string | null = null;
  await browser.waitUntil(
    async () => {
      k = (await browser.execute(
        (t: string) =>
          Array.from(document.querySelectorAll('#lib-grid [data-cover]'))
            .find((c) => c.querySelector(`img[alt="${t}"]`) !== null || (c.textContent ?? '').includes(t))
            ?.getAttribute('data-k') ?? null,
        title,
      )) as string | null;
      return k !== null;
    },
    { timeout: TRANSITION_TIMEOUT, timeoutMsg: `${title} never showed in the grid` },
  );
  return k!;
}

/** The titles of the covers in the open grid. */
async function gridTitles(): Promise<string[]> {
  return (await browser.execute(() =>
    Array.from(document.querySelectorAll('#lib-grid [data-cover]')).map((c) => c.querySelector('img')?.getAttribute('alt') ?? (c.textContent ?? '').trim()),
  )) as string[];
}

/**
 * Types `s` on the physical keyboard into the masked on-screen keyboard,
 * once it has taken focus (a key sent before that is lost), and waits
 * until it shows one dot per character.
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

/** Holds 127.0.0.1:41275 (another app) until it is closed. */
async function holdPort(): Promise<net.Server> {
  const server = net.createServer();
  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(CALLBACK_PORT, '127.0.0.1', () => resolve());
  });
  return server;
}

/** Opens Settings › Game stores › itch.io. */
async function openItchPage(): Promise<void> {
  await tap(testId('tv-tab-settings'));
  await tap(testId('tv-set-rail-stores'));
  await waitText('tv-pane-title', 'Game stores');
  await tap(testId('tv-stores-row-itch'));
  await $(testId('tv-itch-page')).waitForExist({ timeout: TRANSITION_TIMEOUT, timeoutMsg: 'the itch.io page never opened' });
}

/**
 * Stage `tv-itch` (TVItchStore README; docs/stores-itch-plan.md Phase 5), TV
 * mode on the itch harness (the mock itch.io, the fake butlerd and
 * `seed/itch-seed.mjs`: a profile past the welcome, itch.io not connected).
 * Settings › Game stores › itch.io: the not-connected page, port 41275
 * busy (its card and note, nothing opens), the browser sign-in's waiting
 * page and B cancelling it, the API key through the masked on-screen
 * keyboard (refused, then accepted), the connected page; then Library ›
 * itch.io › Available (2 not shown) and the install page's Build radios,
 * the extras note, the compatibility tool for a Windows build and the
 * setup-program note. A Linux build installs. (A setup program with no
 * silent mode failing in TV mode is not covered here.)
 */
describe('tv-itch: itch.io in TV mode', () => {
  before(async () => {
    await $(testId('tv-shell')).waitForExist({ timeout: 20_000, timeoutMsg: 'TV mode never opened' });
    await captureErrors();
    await connectPad(XBOX_PAD);
  });

  after(async () => {
    expect(await pageErrors()).toEqual([]);
  });

  it('Settings › Game stores has an itch.io row between GOG and RomM, not connected', async () => {
    await tap(testId('tv-tab-settings'));
    await tap(testId('tv-set-rail-stores'));
    await waitText('tv-pane-title', 'Game stores');
    expect(await text('tv-stores-row-itch')).toMatch(/itch\.io[\s\S]*Not signed in[\s\S]*Not connected/);
    const rows = (await $$('[data-testid^="tv-stores-row-"]').map((r) => r.getAttribute('data-testid'))) as string[];
    const at = rows.indexOf('tv-stores-row-itch');
    expect(rows[at - 1]).toBe('tv-stores-row-gog');
  });

  it('the not-connected page: the lede, Use an API key instead, butler’s rows, Sign in with itch.io on Start', async () => {
    await tap(testId('tv-stores-row-itch'));
    await $(testId('tv-itch-page')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await waitText('tv-rows-sub', 'Not signed in');
    await waitText('tv-rows-main', 'Sign in with itch.io');
    expect(await text('tv-rows-summary')).toBe('Opens itch.io in the web browser');
    expect(await text('tv-pr-lede')).toMatch(/^Sign in to itch\.io to see the games you own/);
    expect(await pageRow('usekey')).toMatchObject({
      label: 'Use an API key instead',
      sub: 'Make a key on itch.io on any device, then type it here with the on-screen keyboard',
    });
    expect((await pageRow('license')).value).toBe('butler · MIT');
    expect(await $(testId('tv-pr-disconnect')).isExisting()).toBe(false);
    expect(await hints()).toEqual(expect.arrayContaining(['MENU Sign in']));
  });

  it('port 41275 busy: its card and the note, nothing opens, the button stays Sign in with itch.io', async () => {
    const before = openedUrls().length;
    const held = await holdPort();
    try {
      await key('m');
      await waitNotice('itch.io sign-in can’t start | Port 41275 is in use by another app.', 10_000);
    } finally {
      await new Promise<void>((resolve) => held.close(() => resolve()));
    }
    await waitText('tv-pr-error', ITCH.portBusy);
    await waitText('tv-rows-main', 'Sign in with itch.io');
    expect(await $(testId('tv-itch-wait')).isExisting()).toBe(false);
    expect(openedUrls().length).toBe(before);
  });

  it('Sign in with itch.io opens the waiting page (Cancel focused); B cancels with its card', async () => {
    const before = openedUrls().length;
    await key('m');
    await $(testId('tv-itch-wait')).waitForExist({ timeout: TRANSITION_TIMEOUT, timeoutMsg: 'the waiting page never opened' });
    const url = await waitOpenedUrl(before);
    await waitNotice('Opening itch.io in the browser… | It opens over TV mode.');
    expect(await text('tv-itch-wait')).toContain('Finish signing in on this computer’s browser');
    expect(await text('tv-itch-wait')).toContain('The browser needs a mouse and keyboard.');
    expect(await text('tv-itch-wait')).toContain('Waiting for the browser…');
    expect(await text('tv-itch-wait')).not.toMatch(/desktop mode/i);
    await waitFocused('tw-x');
    await key('Escape');
    await waitGone('tv-itch-wait');
    await waitNotice('itch.io sign-in cancelled');
    await $(testId('tv-itch-page')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    // The browser finishing late reaches no one: the listener closed.
    let refused = false;
    await followAuthorize(url).catch(() => {
      refused = true;
    });
    expect(refused).toBe(true);
    await waitText('tv-rows-sub', 'Not signed in');
  });

  it('API key: the key page; Connect waits for a key; a refused key through the masked keyboard says so', async () => {
    await tap(testId('tv-pr-usekey'));
    await $(testId('tv-itch-key')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await waitText('tv-rows-title', 'itch.io API key');
    expect((await pageRow('key')).value).toBe('Not set');
    expect(await hints()).not.toEqual(expect.arrayContaining(['MENU Connect']));
    await tap(testId('tv-pr-key'));
    await typeInOsk(ITCH_BAD_KEY);
    await key('Enter');
    await waitOskClosed();
    expect((await pageRow('key')).value).toBe(`••••••••${ITCH_BAD_KEY.slice(-4)}`);
    expect(await text('tv-itch-key')).not.toContain(ITCH_BAD_KEY);
    await key('m');
    await waitNotice('itch.io didn’t accept that key | Check that you entered all of it, or make a new one.', 10_000);
    await waitText('tv-pr-key-note', 'itch.io didn’t accept that key. Check that you entered all of it, or make a new one.');
  });

  it('API key: the good key connects and goes back to the itch.io page, connected', async () => {
    await tap(testId('tv-pr-key'));
    await typeInOsk(FAKE_STORE_TOKEN);
    await key('Enter');
    await waitOskClosed();
    expect(await text('tv-itch-key')).not.toContain(FAKE_STORE_TOKEN);
    expect((await pageRow('key')).value).toBe(`••••••••${FAKE_STORE_TOKEN.slice(-4)}`);
    await key('m');
    await waitNotice(`Connected to itch.io as ${ITCH.account}`, 15_000).catch(async (e) => {
      const st = (await invoke<{ source: string; last_error: string }[]>('stores_status')).find((s) => s.source === 'itch');
      throw new Error(`${(e as Error).message}; itch.io's last error: ${st?.last_error}`);
    });
    await waitGone('tv-itch-key');
    await $(testId('tv-itch-page')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await waitText('tv-rows-sub', `Signed in as ${ITCH.account}`);
    expect(await $(testId('tv-rows-main')).isExisting()).toBe(false);
    expect(await pageRow('via')).toMatchObject({ label: 'Signed in with', value: 'An API key' });
    await browser.waitUntil(async () => (await pageRow('hidden')).value === '2', { timeout: 15_000, timeoutMsg: 'Not shown never read 2' });
    expect((await pageRow('hidden')).sub).toBe(ITCH.notShown);
    expect((await pageRow('tool')).value).toMatch(/^butler .+ · installed$/);
    expect(await $(testId('tv-pr-disconnect')).isExisting()).toBe(true);
    await key('Escape');
    await waitGone('tv-itch-page');
  });

  it('Library › itch.io › Available lists the four games with “2 not shown”', async () => {
    await tap(testId('tv-tab-library'));
    await tap(testId('tv-lib-rail-store-itch-available'));
    await waitText('tv-lib-name', 'itch.io · Available');
    expect(await text('tv-store-chip-account')).toBe(`Signed in as ${ITCH.account}`);
    await waitText('tv-store-chip-hidden', '2 not shown');
    for (const title of ITCH.shown) await coverK(title);
    const titles = await gridTitles();
    for (const title of ITCH.hidden) expect(titles.join('|')).not.toContain(title);
  });

  it('the install page: Build radios with the Linux build recommended, the extras note, the compatibility tool only for Windows', async () => {
    await focusOn(byK(await coverK('Lantern Drift')));
    await key('Enter');
    await $(testId('tv-store-details')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await waitText('tv-det-title', 'Lantern Drift');
    await waitFocused('sd-install');
    await key('Enter');
    await $(testId('tv-store-install')).waitForExist({ timeout: TRANSITION_TIMEOUT, timeoutMsg: 'the install page never opened' });
    await waitText('tv-rows-title', 'Install Lantern Drift');
    await waitText('tv-rows-sub', /^itch\.io · .+ download$/);
    await browser.waitUntil(async () => (await $(testId('tv-pr-build-81001')).isExisting()), { timeout: TRANSITION_TIMEOUT });
    const linux = await pageRow('build-81001');
    expect(linux.label).toMatch(/runs natively/);
    expect(linux.label).toMatch(/recommended/);
    expect(linux.sub).toMatch(/^lantern-drift-linux\.zip · v1\.2\.0 · /);
    expect(linux.radio).toBe(true);
    const windows = await pageRow('build-81002');
    expect(windows.label).toBe('Windows build · runs with Proton');
    expect(windows.radio).toBe(false);
    expect(await text('tv-pr-build-note')).toBe('Soundtracks, art books and other files that aren’t the game aren’t listed.');
    expect(await $(testId('tv-pr-compat')).isExisting()).toBe(false);
    await tap(testId('tv-pr-build-81002'));
    await browser.waitUntil(async () => (await pageRow('build-81002')).radio === true, { timeout: TRANSITION_TIMEOUT });
    expect((await pageRow('build-81001')).radio).toBe(false);
    await $(testId('tv-pr-compat')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await tap(testId('tv-pr-build-81001'));
    await browser.waitUntil(async () => (await pageRow('build-81001')).radio === true, { timeout: TRANSITION_TIMEOUT });
    expect(await $(testId('tv-pr-setup-note')).isExisting()).toBe(false);
  });

  it('Start installs the chosen Linux build; Downloads shows it installed', async () => {
    await key('m');
    await waitGone('tv-store-install');
    await waitNotice('Lantern Drift added to download queue', 10_000);
    await tap(testId('tv-tab-downloads'));
    await browser.waitUntil(async () => (await dlLines()).some((r) => r.title.startsWith('Lantern Drift') && /^Installed/.test(r.line)), {
      timeout: 30_000,
      timeoutMsg: 'Lantern Drift never finished installing',
    });
    expect((await dlLines()).find((r) => r.title.startsWith('Lantern Drift'))!.kind).toContain('itch.io');
  });

  it('a setup program’s install page: one Build row and TV mode’s setup-program note', async () => {
    await tap(testId('tv-tab-library'));
    await tap(testId('tv-lib-rail-store-itch-available'));
    await waitText('tv-lib-name', 'itch.io · Available');
    await focusOn(byK(await coverK('Brine Keeper')));
    await key('Enter');
    await $(testId('tv-store-details')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await waitText('tv-det-title', 'Brine Keeper');
    await tapK('sd-install');
    await $(testId('tv-store-install')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await browser.waitUntil(async () => (await $(testId('tv-pr-build')).isExisting()), { timeout: TRANSITION_TIMEOUT });
    const one = await pageRow('build');
    expect(one.label).toBe('Windows build · runs with Proton');
    expect(one.sub).toBe('BrineKeeperSetup.exe · setup program');
    expect(await $(testId('tv-pr-build-note')).isExisting()).toBe(false);
    expect(await text('tv-pr-setup-note')).toBe(
      'This build is a setup program. GRID downloads it, then runs it silently under GE-Proton9-20 and adds the game when it finishes. If it can’t run silently, the install stops and says why; the downloaded setup program is kept.',
    );
    expect(await $(testId('tv-pr-compat')).isExisting()).toBe(true);
    await key('Escape');
    await waitGone('tv-store-install');
    await key('Escape');
    await waitGone('tv-store-details');
  });

  it('the itch.io page, connected with a game installed: Disconnect… asks with the desktop’s words', async () => {
    await openItchPage();
    await tap(testId('tv-pr-disconnect'));
    await $(testId('tv-confirm')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    expect(await $(`${testId('tv-confirm')} h2`).getText()).toBe('Disconnect itch.io?');
    expect(await $(`${testId('tv-confirm')} p`).getText()).toMatch(
      /^GRID signs butler out of itch\.io and deletes butler and its files, your itch\.io login with them, from this computer\. The 1 installed game stay/,
    );
    await key('Escape');
    await waitGone('tv-confirm');
  });
});
