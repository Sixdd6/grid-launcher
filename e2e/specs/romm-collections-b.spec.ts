import { mkdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { APP_START_TIMEOUT, configPath, TRANSITION_TIMEOUT } from '../helpers/env.js';
import { askedForVirtual, expectText, textOf } from '../helpers/rommCollections.js';

const testId = (id: string) => `[data-testid="${id}"]`;
const OUT = path.resolve(process.cwd(), '..', 'ctr-out', 'romm-collections');

async function shot(name: string): Promise<void> {
  mkdirSync(OUT, { recursive: true });
  await browser.saveScreenshot(path.join(OUT, `${name}.png`));
}

const COL = (id: string) => `library-rail-romm-collection-${id}`;

/**
 * Stage `romm-collections`, part B: a relaunch on what part A left (RomM
 * connected, Collections folded). The fold is remembered (`[ui]
 * rail_closed`); the chevron opens it again. The Platforms overview: its
 * header and count, one tile per platform with its counts and "No default
 * emulator", and a tile opening its platform. Then Disconnect while a
 * collection shows: Platforms and Collections leave the rail and the view
 * falls back to RomM › Installed.
 */
describe('romm-collections (b): restart, the Platforms overview, Disconnect', () => {
  before(async () => {
    await $(testId('library-rail')).waitForDisplayed({
      timeout: APP_START_TIMEOUT,
      timeoutMsg: 'the Library never appeared on relaunch',
    });
    await $(testId('library-rail-romm-collections')).waitForExist({
      timeout: APP_START_TIMEOUT,
      timeoutMsg: 'the Collections row never showed after the restore',
    });
  });

  it('remembers Collections folded across the restart, and Platforms open', async () => {
    await browser.waitUntil(async () => (await textOf('library-rail-count-romm-collections')) === '4', {
      timeout: APP_START_TIMEOUT,
      timeoutMsg: 'the collections never loaded after the restart',
    });
    await expect($(testId('library-rail-romm-collections-fold'))).toHaveAttribute('aria-expanded', 'false');
    await expect($(testId(COL('handmade-1')))).not.toExist();
    await expect($(testId('library-rail-romm-platforms-fold'))).toHaveAttribute('aria-expanded', 'true');
    await expect($(testId('library-rail-platform-snes'))).toExist();
    const config = readFileSync(configPath(), 'utf8');
    expect(config).toMatch(/rail_closed\s*=\s*\[[^\]]*"romm:collections"/);
    expect(config).not.toMatch(/rail_closed\s*=\s*\[[^\]]*"romm:platforms"/);
  });

  it('the chevron opens the list again (and remembers it)', async () => {
    await $(testId('library-rail-romm-collections-fold')).click();
    await expect($(testId('library-rail-romm-collections-fold'))).toHaveAttribute('aria-expanded', 'true');
    await $(testId(COL('handmade-1'))).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await expect($(testId(COL('handmade-3')))).toExist();
    await browser.waitUntil(() => !/rail_closed\s*=\s*\[[^\]]*"romm:collections"/.test(readFileSync(configPath(), 'utf8')), {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'opening Collections was never written to the config',
    });
  });

  it('the Platforms overview: its count and a tile per platform with its lines', async () => {
    await $(testId('library-rail-romm-platforms')).click();
    await $(testId('romm-platforms-view')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await expect($(testId('library-rail-romm-platforms'))).toHaveAttribute('aria-current', 'page');
    await expectText('library-title', 'RomM · Platforms');
    await expectText('library-count', '3 platforms · 6 games on RomM');
    await expectText('romm-platforms-systems', 'Settings › Systems');
    const tiles = (await browser.execute(() =>
      [...document.querySelectorAll('[data-testid="romm-platform-tiles"] [data-testid^="romm-platform-tile-"]')].map((t) => t.getAttribute('data-testid')),
    )) as string[];
    expect(tiles).toEqual(['romm-platform-tile-arcade', 'romm-platform-tile-snes', 'romm-platform-tile-win']);
    await expectText('romm-platform-tile-snes', 'Super Nintendo Entertainment System 3 games on RomM · 1 installed No default emulator');
    await expectText('romm-platform-tile-arcade', 'Arcade 2 games on RomM · 0 installed No default emulator');
    // Windows games run natively: no emulator line.
    await expectText('romm-platform-tile-win', 'Windows 9x 1 game on RomM · 0 installed');
    await shot('b-platforms-overview');
  });

  it('the Platforms search narrows the tiles', async () => {
    await $(testId('library-search')).setValue('nintendo');
    await browser.waitUntil(async () => !(await $(testId('romm-platform-tile-arcade')).isExisting()), {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'the search never narrowed the platform tiles',
    });
    await expect($(testId('romm-platform-tile-snes'))).toExist();
    await $(testId('library-search')).setValue('zzz');
    await $(testId('library-empty')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await expectText('library-empty', 'No platforms match “zzz”');
    await $(testId('library-search')).setValue('');
    await $(testId('romm-platform-tile-arcade')).waitForExist({ timeout: TRANSITION_TIMEOUT });
  });

  it('a platform tile opens that platform', async () => {
    await $(testId('romm-platform-tile-snes')).click();
    await $(testId('server-platform-header')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await $(testId('game-card-101')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await expect($(testId('library-rail-platform-snes'))).toHaveAttribute('aria-current', 'page');
  });

  it('Disconnect while a collection shows: Platforms and Collections go, the view falls back to RomM › Installed', async () => {
    await $(testId(COL('handmade-2'))).click();
    await $(testId('romm-collection-view')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await $(testId('nav-settings')).click();
    await $(testId('settings-nav-stores')).click();
    await $(testId('romm-card-disconnect')).waitForClickable({ timeout: TRANSITION_TIMEOUT });
    await $(testId('romm-card-disconnect')).click();
    await $(testId('romm-disconnect-go')).click();
    await $(testId('nav-library')).click();
    await browser.waitUntil(async () => (await $(testId('library-rail-romm-installed')).getAttribute('aria-current')) === 'page', {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'the selection never fell back to RomM › Installed after Disconnect',
    });
    for (const id of ['library-rail-romm-platforms', 'library-rail-romm-collections', 'library-rail-platform-snes', COL('handmade-2'), COL('handmade-3')]) {
      await expect($(testId(id))).not.toExist();
    }
    await expect($(testId('romm-collection-view'))).not.toExist();
    await expect($(testId('library-rail-romm-installed-flag'))).toHaveText('off');
    await expect($(testId('library-card-101'))).toExist();
    expect(await askedForVirtual()).toBe(false);
    await shot('b-disconnected');
  });
});
