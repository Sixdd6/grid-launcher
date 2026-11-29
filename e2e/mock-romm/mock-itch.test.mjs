// node --test e2e/mock-romm/mock-itch.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";

import { startMockItch, AUTHORIZE_PATH, CLIENT_ID, GOOD_CODE, REDIRECT_URI } from "./mock-itch.mjs";

async function withMock(fn) {
  const mock = await startMockItch({ port: 0, logPath: null });
  try {
    await fn(mock);
  } finally {
    await mock.close();
  }
}

const params = (over = {}) => new URLSearchParams({
  client_id: CLIENT_ID,
  scope: "profile:me profile:owned",
  response_type: "code",
  redirect_uri: REDIRECT_URI,
  state: "st-123",
  code_challenge: "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG",
  code_challenge_method: "S256",
  ...over,
});

const authorize = (mock, over) => fetch(`${mock.url}${AUTHORIZE_PATH}?${params(over)}`, { redirect: "manual" });

test("GRID's authorize request redirects to the callback with the code and the state", async () => {
  await withMock(async (mock) => {
    const res = await authorize(mock);
    assert.equal(res.status, 302);
    const target = new URL(res.headers.get("location"));
    assert.equal(`${target.origin}${target.pathname}`, REDIRECT_URI);
    assert.equal(target.searchParams.get("code"), GOOD_CODE);
    assert.equal(target.searchParams.get("state"), "st-123");
    assert.equal(target.searchParams.get("error"), null);
  });
});

test("a denial redirects with error=access_denied, by query or by the control route", async () => {
  await withMock(async (mock) => {
    const byQuery = new URL((await authorize(mock, { deny: "1" })).headers.get("location"));
    assert.equal(byQuery.searchParams.get("error"), "access_denied");
    assert.equal(byQuery.searchParams.get("code"), null);
    assert.equal(byQuery.searchParams.get("state"), "st-123");
    await fetch(`${mock.url}/__e2e__/deny`, { method: "POST" });
    const byHook = new URL((await authorize(mock)).headers.get("location"));
    assert.equal(byHook.searchParams.get("error"), "access_denied");
    await fetch(`${mock.url}/__e2e__/allow`, { method: "POST" });
    const allowed = new URL((await authorize(mock)).headers.get("location"));
    assert.equal(allowed.searchParams.get("code"), GOOD_CODE);
    assert.deepEqual(await (await fetch(`${mock.url}/__e2e__/state`)).json(), { authorizeLoads: 3, denied: false });
  });
});

test("a request that is not GRID's is a 400 page", async () => {
  await withMock(async (mock) => {
    for (const over of [
      { client_id: "0123456789abcdef0123456789abcdef" },
      { redirect_uri: "urn:ietf:wg:oauth:2.0:oob" },
      { code_challenge_method: "plain" },
      { code_challenge: "" },
      { response_type: "token" },
      { state: "" },
    ]) {
      const res = await authorize(mock, over);
      assert.equal(res.status, 400, JSON.stringify(over));
      assert.match(await res.text(), /id="oauth-error"/);
    }
  });
});

test("covers are PNGs; the request log never holds a query string", async () => {
  await withMock(async (mock) => {
    const cover = await fetch(`${mock.url}/covers/71001.png`);
    assert.equal(cover.status, 200);
    assert.equal(cover.headers.get("content-type"), "image/png");
    const bytes = Buffer.from(await cover.arrayBuffer());
    assert.equal(bytes.subarray(1, 4).toString("ascii"), "PNG");
    assert.equal((await fetch(`${mock.url}/covers/../x.png`)).status, 404);
    await authorize(mock);
    const text = JSON.stringify(mock.requestLog);
    assert.doesNotMatch(text, /st-123/);
    assert.doesNotMatch(text, /code_challenge/);
    assert.doesNotMatch(text, new RegExp(GOOD_CODE));
    assert.ok(mock.requestLog.some((r) => r.path === AUTHORIZE_PATH));
  });
});
