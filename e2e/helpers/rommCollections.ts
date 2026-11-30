// Helpers the `romm-collections` and `tv-romm-collections` specs share
// (RommStorefront README § RomM › Platforms and Collections). The mock's
// collections come from e2e/fixtures/collections.json: yours are
// Favourites (handmade 1), Couch co-op (handmade 2) and the smart Super
// Nintendo picks (smart 1); Arcade night (handmade 3) is a friend's public
// one; the friend's private stash (handmade 4) and the virtual Platformer
// must never show.
import { mockUrl } from './env.js';

/** The mock's live request log (`GET /__e2e__/requests`). */
export async function mockRequests(): Promise<{ method: string; path: string }[]> {
  return (await (await fetch(`${mockUrl()}/__e2e__/requests`)).json()) as { method: string; path: string }[];
}

/** Whether GRID ever asked the mock for RomM's virtual collections. */
export async function askedForVirtual(): Promise<boolean> {
  return (await mockRequests()).some((r) => r.path.startsWith('/api/collections/virtual'));
}

/** The text of the element with test id `id`, whitespace collapsed (hidden elements too). */
export async function textOf(id: string): Promise<string> {
  return ((await browser.execute((s: string) => document.querySelector(s)?.textContent ?? '', `[data-testid="${id}"]`)) as string)
    .replace(/\s+/g, ' ')
    .trim();
}

/** `s` without any whitespace: a tile or row whose parts are separate elements may or may not join them with a space. */
export const squash = (s: string): string => s.replace(/\s+/g, '');

/** Expects the element's text to read `want`, ignoring where whitespace falls between its parts. */
export async function expectText(id: string, want: string): Promise<void> {
  const got = await textOf(id);
  if (squash(got) !== squash(want)) throw new Error(`${id} reads "${got}", not "${want}"`);
}
