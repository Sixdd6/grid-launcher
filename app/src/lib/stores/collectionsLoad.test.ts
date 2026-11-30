import { afterEach, describe, expect, it, vi } from 'vitest';
import { colsOnScreen, deferLoad, DEFER_MS, hiddenReloadNeeded, itchIdsToLoad, runLimited, sameAnswer } from './collectionsLoad';
import type { ItchColGames } from '../gamestores/itchCollections';

afterEach(() => {
  vi.useRealTimers();
});

describe('deferLoad', () => {
  it('runs once, after the delay (no idle callback here)', () => {
    vi.useFakeTimers();
    const fn = vi.fn();
    const d = deferLoad(fn);
    expect(d.pending).toBe(true);
    vi.advanceTimersByTime(DEFER_MS - 1);
    expect(fn).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(fn).toHaveBeenCalledTimes(1);
    expect(d.pending).toBe(false);
    d.flush();
    vi.advanceTimersByTime(10_000);
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it('flush runs it at once, and only once', () => {
    vi.useFakeTimers();
    const fn = vi.fn();
    const d = deferLoad(fn);
    d.flush();
    expect(fn).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(10_000);
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it('cancel never runs it', () => {
    vi.useFakeTimers();
    const fn = vi.fn();
    const d = deferLoad(fn);
    d.cancel();
    d.flush();
    vi.advanceTimersByTime(10_000);
    expect(fn).not.toHaveBeenCalled();
    expect(d.pending).toBe(false);
  });
});

describe('runLimited', () => {
  it('runs every item, never more than the limit at once, past a failure', async () => {
    let running = 0;
    let most = 0;
    const done: number[] = [];
    await runLimited([1, 2, 3, 4, 5], 2, async (n) => {
      running++;
      most = Math.max(most, running);
      await new Promise((r) => setTimeout(r, 1));
      running--;
      if (n === 2) throw new Error('boom');
      done.push(n);
    });
    expect(most).toBe(2);
    expect(done.sort()).toEqual([1, 3, 4, 5]);
  });

  it('settles at once with nothing to do', async () => {
    const fn = vi.fn(async () => {});
    await runLimited([], 2, fn);
    expect(fn).not.toHaveBeenCalled();
  });
});

describe('colsOnScreen', () => {
  it('reads each store’s overview and collection keys, and nothing else', () => {
    expect(colsOnScreen('store:itch:collections')).toEqual({ store: 'itch', kind: 'all' });
    expect(colsOnScreen('store:itch:collection:5101')).toEqual({ store: 'itch', kind: 'one', id: 5101 });
    expect(colsOnScreen('store:steam:collections')).toMatchObject({ store: 'steam', kind: 'all' });
    expect(colsOnScreen('store:gog:collection:hidden')).toMatchObject({ store: 'gog', kind: 'one' });
    expect(colsOnScreen('romm:collections')).toEqual({ store: 'romm', kind: 'all' });
    expect(colsOnScreen('romm:collection:handmade:7')).toEqual({ store: 'romm', kind: 'one', id: 'handmade:7' });
    expect(colsOnScreen('store:itch:installed')).toBeNull();
    expect(colsOnScreen('all')).toBeNull();
    expect(colsOnScreen(null)).toBeNull();
  });
});

describe('itchIdsToLoad', () => {
  const ok: ItchColGames = { phase: 'ok', data: { collection_id: 1, games: [], hidden: 0 }, code: '', message: '' };
  const ids = [1, 2, 3];

  it('loads nothing while no collections view shows', () => {
    expect(itchIdsToLoad(null, ids, {}, new Set())).toEqual([]);
  });

  it('an open collection loads only its own games, once', () => {
    expect(itchIdsToLoad({ kind: 'one', id: 2 }, ids, {}, new Set())).toEqual([2]);
    expect(itchIdsToLoad({ kind: 'one', id: 2 }, ids, { 2: ok }, new Set())).toEqual([]);
  });

  it('again once the list reloaded since (stale)', () => {
    expect(itchIdsToLoad({ kind: 'one', id: 2 }, ids, { 2: ok }, new Set([2]))).toEqual([2]);
  });

  it('the overview loads every tile not loaded yet', () => {
    expect(itchIdsToLoad({ kind: 'all' }, ids, { 2: ok }, new Set())).toEqual([1, 3]);
    expect(itchIdsToLoad({ kind: 'all' }, ids, { 1: ok, 2: ok, 3: ok }, new Set([3]))).toEqual([3]);
  });

  it('a collection that went away shows the overview, so its tiles load', () => {
    expect(itchIdsToLoad({ kind: 'one', id: 9 }, ids, {}, new Set())).toEqual([1, 2, 3]);
  });
});

describe('hiddenReloadNeeded', () => {
  it('no reload while the collections and the library agree (in any order)', () => {
    expect(hiddenReloadNeeded(['a', 'b'], ['b', 'a'], null)).toEqual({ reload: false, next: null });
  });

  it('reloads once for a new disagreement, never again for the same one', () => {
    const first = hiddenReloadNeeded(['a', 'b'], ['a'], null);
    expect(first.reload).toBe(true);
    // The library reloaded and still disagrees: no second reload (no loop).
    const second = hiddenReloadNeeded(['b', 'a'], ['a'], first.next);
    expect(second).toEqual({ reload: false, next: first.next });
    // Another game hidden: a new disagreement reloads once more.
    expect(hiddenReloadNeeded(['a', 'b', 'c'], ['a'], second.next).reload).toBe(true);
  });

  it('agreeing again forgets the last one, so the same disagreement later reloads', () => {
    const first = hiddenReloadNeeded(['a', 'b'], ['a'], null);
    const agree = hiddenReloadNeeded(['a', 'b'], ['a', 'b'], first.next);
    expect(agree.next).toBeNull();
    expect(hiddenReloadNeeded(['a', 'b'], ['a'], agree.next).reload).toBe(true);
  });
});

describe('sameAnswer', () => {
  it('compares by data', () => {
    expect(sameAnswer([{ id: 1, title: 'x' }], [{ id: 1, title: 'x' }])).toBe(true);
    expect(sameAnswer([{ id: 1, title: 'x' }], [{ id: 1, title: 'y' }])).toBe(false);
    expect(sameAnswer(null, null)).toBe(true);
  });
});
