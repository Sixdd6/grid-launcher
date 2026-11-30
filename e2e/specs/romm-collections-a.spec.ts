import { mkdirSync } from 'node:fs';
import path from 'node:path';
import { mockUrl, TRANSITION_TIMEOUT, APP_START_TIMEOUT } from '../helpers/env.js';
import { connectRomm } from '../helpers/romm.js';
import { askedForVirtual, expectText, squash, textOf } from '../helpers/rommCollections.js';

const testId = (id: string) => `[data-testid="${id}"]`;
const OUT = path.resolve(process.cwd(), '..', 'ctr-out', 'romm-collections');

/** A screenshot for the design parity check (ctr-out/ is git-ignored). */
async function shot(name: string): Promise<void> {
  mkdirSync(OUT, { recursive: true });
  await browser.saveScreenshot(path.join(OUT, `${name}.png`));
}

/** The RomM group's row and chevron test ids, top to bottom. */
async function rommRail(): Promise<string[]> {
  return (await browser.execute(() =>
    [...document.querySelectorAll('[data-testid="library-rail"] button')]
      .map((b) => b.getAttribute('data-testid') ?? '')
      .filter((id) => id.startsWith('library-rail-romm-') || id.startsWith('library-rail-platform-'))
      .filter((id) => !id.endsWith('-flag')),
  )) as string[];
}

const COL = (id: string) => `library-rail-romm-collection-${id}`;

/**
 * Stage `romm-collections`, part A (RommStorefront README § RomM ›
 * Platforms and Collections): a fresh profile with Super Mario World (rom
 * 101) installed connects RomM. The group reads Installed, Platforms ▸ with
 * the three platforms, Collections ▸ with yours (Favourites first with its
 * star, then by name, the smart one with its funnel), the Public caption and
 * the friend's Arcade night; the friend's private stash and the virtual
 * collection never show, and GRID never asks for virtual collections. The
 * Collections overview's Yours and Public groups; Couch co-op from its tile
 * (Play on Super Mario World, Install on the rest), the smart collection's
 * chip, Arcade night's owner; folding Collections while Couch co-op shows
 * holds it. Part B restarts on the fold.
 */
describe('romm-collections (a): the rail, the overview and a collection', () => {
  before(async () => {
    await connectRomm();
    await $(testId('library-rail-romm-collections')).waitForExist({
      timeout: APP_START_TIMEOUT,
      timeoutMsg: 'the Collections row never showed after connecting',
    });
  });

  it('reads Installed, Platforms ▸ (the platforms nested), Collections ▸ (yours, then public)', async () => {
    await browser.waitUntil(async () => (await textOf('library-rail-count-romm-collections')) === '4', {
      timeout: APP_START_TIMEOUT,
      timeoutMsg: 'the Collections row never counted 4',
    });
    expect(await rommRail()).toEqual([
      'library-rail-romm-installed',
      'library-rail-romm-platforms-fold',
      'library-rail-romm-platforms',
      'library-rail-platform-arcade',
      'library-rail-platform-snes',
      'library-rail-platform-win',
      'library-rail-romm-collections-fold',
      'library-rail-romm-collections',
      COL('handmade-1'),
      COL('handmade-2'),
      COL('smart-1'),
      COL('handmade-3'),
    ]);
    await expect($(testId('library-rail-count-romm-platforms'))).toHaveText('3');
    await expect($(testId('library-rail-romm-platforms-fold'))).toHaveAttribute('aria-expanded', 'true');
    await expect($(testId('library-rail-romm-collections-fold'))).toHaveAttribute('aria-expanded', 'true');
    await expectText(COL('handmade-1'), 'Favourites 1');
    await expectText(COL('handmade-2'), 'Couch co-op 3');
    await expectText(COL('smart-1'), 'Super Nintendo picks 3');
    await expectText(COL('handmade-3'), 'Arcade night 2');
  });

  it('marks Favourites with a star and the smart collection with a funnel; Public sits before the friend’s', async () => {
    const marks = (await browser.execute(() => {
      const of = (id: string) =>
        [...document.querySelectorAll(`[data-testid="library-rail-romm-collection-${id}"] .rail-mark-ic`)].map(
          (m) => `${m.classList.contains('star') ? 'star' : 'mark'}:${m.getAttribute('title') ?? ''}`,
        );
      return { fav: of('handmade-1'), couch: of('handmade-2'), smart: of('smart-1'), arcade: of('handmade-3') };
    })) as Record<string, string[]>;
    expect(marks).toEqual({
      fav: ['star:Favourites'],
      couch: [],
      smart: ['mark:Smart collection: RomM fills it from its rules'],
      arcade: [],
    });
    // The caption is not a row: a separator right before Arcade night, with its hairline (yours are above).
    const sep = (await browser.execute(() => {
      const all = [...document.querySelectorAll('[data-testid="library-rail"] [role="separator"]')];
      return all.map((s) => ({
        label: s.getAttribute('aria-label'),
        text: (s.textContent ?? '').trim(),
        next: s.nextElementSibling?.getAttribute('data-testid') ?? null,
        line: !s.classList.contains('first'),
        focusable: s.matches('button, [tabindex]'),
      }));
    })) as unknown[];
    expect(sep).toEqual([{ label: 'Public collections', text: 'Public', next: COL('handmade-3'), line: true, focusable: false }]);
    await expect($(testId(COL('handmade-3')))).toHaveAttribute('title', 'Arcade night · by friend');
    await shot('a-rail');
  });

  it('never shows the friend’s private stash or a virtual collection, and never asks for virtual ones', async () => {
    const names = (await browser.execute(() =>
      [...document.querySelectorAll('[data-testid^="library-rail-romm-collection-"]')].map((b) => (b.textContent ?? '').trim()),
    )) as string[];
    expect(names.some((n) => n.includes('secret stash'))).toBe(false);
    expect(names.some((n) => n.includes('Platformer'))).toBe(false);
    await expect($(testId(COL('handmade-4')))).not.toExist();
    expect(await askedForVirtual()).toBe(false);
  });

  it('the Collections overview groups Yours and Public, with each tile’s lines', async () => {
    await $(testId('library-rail-romm-collections')).click();
    await $(testId('romm-collections-view')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await expect($(testId('library-rail-romm-collections'))).toHaveAttribute('aria-current', 'page');
    await expectText('library-title', 'RomM · Collections');
    expect(await textOf('library-count')).toMatch(/^3 yours · 1 public · updated /);
    await expect($(testId('romm-collections-refresh'))).toExist();
    const tiles = (await browser.execute(() => {
      const ids = (s: string) => [...document.querySelectorAll(`[data-testid="${s}"] [data-testid^="romm-collection-tile-"]`)].map((t) => t.getAttribute('data-testid'));
      return { yours: ids('romm-collections-yours'), pub: ids('romm-collections-public') };
    })) as { yours: string[]; pub: string[] };
    expect(tiles).toEqual({
      yours: ['romm-collection-tile-handmade-1', 'romm-collection-tile-handmade-2', 'romm-collection-tile-smart-1'],
      pub: ['romm-collection-tile-handmade-3'],
    });
    await expectText('romm-collection-tile-handmade-1', 'Favourites 1 game');
    await expectText('romm-collection-tile-handmade-2', 'Couch co-op 3 games Two pads, one sofa.');
    await expectText('romm-collection-tile-smart-1', 'Super Nintendo picks Smart · 3 games Platform: Super Nintendo Entertainment System');
    await expectText('romm-collection-tile-handmade-3', 'Arcade night 2 games · by friend Shared by a friend.');
    const host = new URL(mockUrl()).host;
    expect(await textOf('romm-collections-public')).toContain(`Shared by other people on ${host}.`);
    expect(await textOf('romm-collections-view')).not.toContain('secret stash');
    await shot('a-collections-overview');
  });

  it('the smart collection: the Smart chip with its rule, no description', async () => {
    await $(testId(COL('smart-1'))).click();
    await $(testId('romm-collection-view')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await browser.waitUntil(async () => (await textOf('library-count')) === '3 games · 1 installed', {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: `the smart collection's count never read "3 games · 1 installed" (${await textOf('library-count')})`,
    });
    await expectText('library-title', 'Super Nintendo picks · RomM collection');
    await expectText('romm-collection-smart', 'Smart · Platform: Super Nintendo Entertainment System');
    await expect($(testId('romm-collection-description'))).not.toExist();
    await expect($(testId('romm-collection-public'))).not.toExist();
    await expect($(testId(COL('smart-1')))).toHaveAttribute('aria-current', 'page');
    await shot('a-smart');
  });

  it('a friend’s public collection: its owner in the count, no Smart or Public chip', async () => {
    await $(testId(COL('handmade-3'))).click();
    await browser.waitUntil(async () => squash(await textOf('library-title')) === squash('Arcade night · RomM collection'), {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: 'Arcade night never opened',
    });
    await browser.waitUntil(async () => (await textOf('library-count')) === '2 games · 0 installed · by friend', {
      timeout: TRANSITION_TIMEOUT,
      timeoutMsg: `Arcade night's count never read "2 games · 0 installed · by friend" (${await textOf('library-count')})`,
    });
    await expect($(testId('romm-collection-smart'))).not.toExist();
    await expect($(testId('game-card-201'))).toExist();
    await expect($(testId('game-card-301'))).toExist();
  });

  it('a tile opens Couch co-op: its games, Play on the installed one and Install on the others', async () => {
    await $(testId('library-rail-romm-collections')).click();
    await $(testId('romm-collection-tile-handmade-2')).waitForClickable({ timeout: TRANSITION_TIMEOUT });
    await $(testId('romm-collection-tile-handmade-2')).click();
    await $(testId('romm-collection-view')).waitForDisplayed({ timeout: TRANSITION_TIMEOUT });
    await $(testId('game-card-201')).waitForExist({ timeout: TRANSITION_TIMEOUT });
    await expectText('library-title', 'Couch co-op · RomM collection');
    await expectText('library-count', '3 games · 1 installed');
    await expectText('romm-collection-description', 'Two pads, one sofa.');
    await expect($(testId(COL('handmade-2')))).toHaveAttribute('aria-current', 'page');
    // RomM's order for the collection; the friend's games stay out.
    const cards = (await browser.execute(() =>
      [...document.querySelectorAll('[data-testid^="game-card-"]')].map((c) => c.getAttribute('data-testid')),
    )) as string[];
    expect(cards).toEqual(['game-card-101', 'game-card-102', 'game-card-201']);
    await expectText('card-primary-101', 'Play');
    await expectText('card-primary-102', 'Install');
    await expectText('card-primary-201', 'Install');
    await expect($(testId('installed-badge-101'))).toExist();
    await expect($(testId('installed-badge-201'))).not.toExist();
    // A collection spans platforms: each card carries its platform tag.
    await expect($(testId('card-platform-101'))).toExist();
    await expect($(testId('card-platform-201'))).toExist();
    await expectText('romm-collection-noemu', 'No default emulator: Super Nintendo Entertainment System, Arcade');
    await expectText('romm-collection-backup-all', 'Backup all 3…');
    await shot('a-couch-coop');
  });

  it('folding Collections while Couch co-op shows holds it', async () => {
    await $(testId('library-rail-romm-collections-fold')).click();
    await expect($(testId('library-rail-romm-collections-fold'))).toHaveAttribute('aria-expanded', 'false');
    await $(testId(COL('handmade-2'))).waitForExist({ timeout: TRANSITION_TIMEOUT, reverse: true });
    await expect($(testId(COL('handmade-1')))).not.toExist();
    await expect($(testId('library-rail-romm-collections'))).toHaveAttribute('aria-current', 'page');
    const holds = (await browser.execute(
      () => document.querySelector('[data-testid="library-rail-romm-collections"]')?.parentElement?.getAttribute('title') ?? null,
    )) as string | null;
    expect(holds).toBe('Showing Collections › Couch co-op');
    // The view stays.
    await expect($(testId('romm-collection-view'))).toBeDisplayed();
    await expectText('library-title', 'Couch co-op · RomM collection');
    // Platforms stays open.
    await expect($(testId('library-rail-platform-snes'))).toExist();
    await shot('a-collections-folded-holding');
  });
});
