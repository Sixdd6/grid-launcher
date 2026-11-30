import { mkdirSync } from 'node:fs';
import path from 'node:path';
import { APP_START_TIMEOUT, mockUrl, TRANSITION_TIMEOUT } from '../helpers/env.js';
import { tvRailKeys, tvRailTo } from '../helpers/romm.js';
import { askedForVirtual, expectText, squash, textOf } from '../helpers/rommCollections.js';
import { focused, key, waitFocused, waitTab } from '../helpers/tv.js';
import { tapK } from '../helpers/tvBackups.js';
import { captureErrors, pageErrors } from '../helpers/tvDetails.js';

const testId = (id: string) => `[data-testid="${id}"]`;
const OUT = path.resolve(process.cwd(), '..', 'ctr-out', 'tv-romm-collections');

async function shot(name: string): Promise<void> {
  mkdirSync(OUT, { recursive: true });
  await browser.saveScreenshot(path.join(OUT, `${name}.png`));
}

/** The RomM group's rail keys (Installed, Platforms and Collections with their nested rows). */
async function rommKeys(): Promise<string[]> {
  return (await tvRailKeys()).filter((k) => k.startsWith('r-romm:') || k.startsWith('r-platform:'));
}

async function waitTextOf(id: string, want: string): Promise<void> {
  let last = '';
  await browser
    .waitUntil(
      async () => {
        last = await textOf(id);
        return squash(last) === squash(want);
      },
      { timeout: APP_START_TIMEOUT },
    )
    .catch(() => {
      throw new Error(`${id} never read "${want}" (it reads "${last}")`);
    });
}

const COLS = 'r-romm:collections';
const NESTED = ['r-romm:collection:handmade:1', 'r-romm:collection:handmade:2', 'r-romm:collection:smart:1', 'r-romm:collection:handmade:3'];

/**
 * Stage `tv-romm-collections`, part B (TVRommStorefront README § Library ›
 * RomM › Platforms and Collections): --tv on the profile part A connected.
 * The RomM folder reads Installed, Platforms with its platforms, Collections
 * with yours, the PUBLIC caption (not focusable: Down skips it) and the
 * friend's Arcade night. Focus on Collections shows its overview; A folds
 * and unfolds the list; Right goes into the tiles; A on a tile opens that
 * collection with focus in its grid; the collection header's count,
 * description and chips (No default emulator, Smart · <rule>, the owner).
 */
describe('tv-romm-collections (b): Library › RomM › Collections in TV mode', () => {
  before(async () => {
    await $(testId('tv-tabs')).waitForDisplayed({ timeout: APP_START_TIMEOUT, timeoutMsg: 'TV mode never showed its shell' });
    await captureErrors();
    await waitTab('library');
  });

  after(async () => {
    expect(await pageErrors()).toEqual([]);
  });

  it('the rail: Installed, Platforms with its platforms, Collections with yours then public', async () => {
    await browser.waitUntil(async () => (await rommKeys()).includes('r-romm:collection:handmade:3'), {
      timeout: APP_START_TIMEOUT,
      timeoutMsg: 'the TV rail never listed the collections',
    });
    expect(await rommKeys()).toEqual([
      'r-romm:installed',
      'r-romm:platforms',
      'r-platform:arcade',
      'r-platform:snes',
      'r-platform:win',
      COLS,
      ...NESTED,
    ]);
    await waitTextOf('tv-lib-rail-count-romm-collections', '4');
    await waitTextOf('tv-lib-rail-count-romm-platforms', '3');
    await expectText('tv-lib-rail-romm-collection-handmade-1', 'Favourites 1');
    await expectText('tv-lib-rail-romm-collection-handmade-3', 'Arcade night 2');
    const marks = (await browser.execute(() => {
      const of = (id: string) =>
        [...document.querySelectorAll(`[data-testid="tv-lib-rail-romm-collection-${id}"] .trc-mark`)].map((m) => m.getAttribute('aria-label'));
      return { fav: of('handmade-1'), couch: of('handmade-2'), smart: of('smart-1') };
    })) as Record<string, string[]>;
    expect(marks).toEqual({ fav: ['Favourites'], couch: [], smart: ['Smart collection: RomM fills it from its rules'] });
    expect(await askedForVirtual()).toBe(false);
  });

  it('the PUBLIC caption sits before Arcade night and is not focusable: Down skips it', async () => {
    const caption = (await browser.execute(() => {
      const c = document.querySelector('[data-testid="tv-lib-romm-public-caption"]');
      return {
        text: (c?.textContent ?? '').trim(),
        k: c?.getAttribute('data-k') ?? null,
        next: c?.nextElementSibling?.getAttribute('data-testid') ?? null,
      };
    })) as { text: string; k: string | null; next: string | null };
    expect(caption).toEqual({ text: 'Public', k: null, next: 'tv-lib-rail-romm-collection-handmade-3' });
    await tvRailTo('r-romm:collection:smart:1');
    await key('ArrowDown');
    await waitFocused('r-romm:collection:handmade:3');
  });

  it('focus on Collections shows the overview; A folds the list and A opens it again', async () => {
    await tvRailTo(COLS);
    await $(testId('tv-romm-cols-header')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await waitTextOf('tv-lib-name', 'RomM · Collections');
    expect(await textOf('tv-lib-count')).toMatch(/^3 yours · 1 public · updated /);
    const host = new URL(mockUrl()).host;
    expect(await textOf('tv-romm-cols-tiles')).toContain(`shared by other people on ${host}`);
    await shot('overview');
    await key('Enter');
    await browser.waitUntil(async () => !(await rommKeys()).some((k) => NESTED.includes(k)), {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'A never folded the collections',
    });
    await expect($(testId('tv-lib-romm-public-caption'))).not.toExist();
    await expect($(testId('tv-lib-rail-romm-collections'))).toHaveAttribute('aria-expanded', 'false');
    expect(await focused()).toBe(COLS);
    await key('Enter');
    await browser.waitUntil(async () => {
      const keys = await rommKeys();
      return NESTED.every((k) => keys.includes(k));
    }, {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'A never unfolded the collections',
    });
    await expect($(testId('tv-lib-rail-romm-collections'))).toHaveAttribute('aria-expanded', 'true');
  });

  it('Right goes into the tiles, Favourites first', async () => {
    await key('ArrowRight');
    await waitFocused('tc-handmade:1');
    await expectText('tv-romm-collection-tile-handmade-1', 'Favourites 1 game');
    await expectText('tv-romm-collection-tile-smart-1', 'Super Nintendo picks Smart · 3 games Platform: Super Nintendo Entertainment System');
    await expectText('tv-romm-collection-tile-handmade-3', 'Arcade night 2 games · by friend Shared by a friend.');
  });

  it('A on a tile opens Couch co-op with focus in its grid', async () => {
    await tapK('tc-handmade:2');
    await $(testId('tv-romm-collection-header')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await waitTextOf('tv-lib-name', 'Couch co-op · RomM collection');
    let last: string | null = null;
    await browser
      .waitUntil(
        async () => {
          last = await focused();
          return /^cg\d+$/.test(last ?? '');
        },
        { timeout: TRANSITION_TIMEOUT },
      )
      .catch(() => {
        throw new Error(`focus never went into the collection's grid (focused: ${last})`);
      });
    await $(testId('tv-cover-cg201')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    const covers = (await browser.execute(() =>
      [...document.querySelectorAll('[data-testid="tv-lib-grid"] [data-testid^="tv-cover-cg"]')].map((c) => c.getAttribute('data-testid')),
    )) as string[];
    expect(covers).toEqual(['tv-cover-cg101', 'tv-cover-cg102', 'tv-cover-cg201']);
    await expect($(testId('tv-lib-rail-romm-collection-handmade-2'))).toHaveAttribute('aria-current', 'true');
  });

  it('the collection header: its count, description, No default emulator and Backup all', async () => {
    await waitTextOf('tv-lib-count', '3 games · 1 installed');
    await expectText('tv-romm-collection-description', 'Two pads, one sofa.');
    await expectText('tv-romm-collection-noemu', 'No default emulator: Super Nintendo Entertainment System, Arcade');
    await expectText('tv-romm-collection-backup-all', 'Backup all 3…');
    await expect($(testId('tv-romm-collection-smart'))).not.toExist();
    await expect($(testId('tv-romm-collection-public'))).not.toExist();
    await shot('couch-coop');
  });

  it('the smart collection’s header: Smart · its rule, no description', async () => {
    await tvRailTo('r-romm:collection:smart:1');
    await waitTextOf('tv-lib-name', 'Super Nintendo picks · RomM collection');
    await waitTextOf('tv-lib-count', '3 games · 1 installed');
    await expectText('tv-romm-collection-smart', 'Smart · Platform: Super Nintendo Entertainment System');
    await expect($(testId('tv-romm-collection-description'))).not.toExist();
    await shot('smart');
  });

  it('a friend’s public collection: “by friend” in the count', async () => {
    await tvRailTo('r-romm:collection:handmade:3');
    await waitTextOf('tv-lib-name', 'Arcade night · RomM collection');
    await waitTextOf('tv-lib-count', '2 games · 0 installed · by friend');
    await expectText('tv-romm-collection-description', 'Shared by a friend.');
    await expect($(testId('tv-romm-collection-smart'))).not.toExist();
  });
});
