// itch.io in TV mode (TVItchStore README; prototype `tvitch.js`): what the
// itch.io page, the waiting-for-the-browser page, the API key page, the
// Build choice, the game page and Downloads say with a controller. TV mode
// is complete on its own: nothing here sends the person to desktop mode.
// itch.io's shared rules (sign-in error kinds, build titles, the hidden
// counts) are `gamestores/itch.ts`'s, imported; this module holds only where
// the TV prototype words or lays things out its own way. Pure.
import type { DownloadEntry, StoreGame, StoreInstallOptions, StoreStatus, StoreVersionOption } from '../../api';
import {
  isItchGameRow,
  ITCH_BUILD_NOTE,
  itchBuildSub,
  itchBuildTitle,
  itchDisconnectConfirm,
  itchNotConnectedLede,
  itchNotShownLine,
  itchSignInCard,
  type ItchBuildsInfo,
  type ItchKeyError,
  type ItchSignInError,
} from '../../gamestores/itch';
import { sizeGb, toolSize } from '../../gamestores/text';
import type { Seg } from './storeWords';

// ── The itch.io page (Settings › Game stores › itch.io) ─────────────────

/** TV's red line under the lede for each sign-in error (`other`: the backend's reason). */
export const ITCH_TV_ERRORS: Record<Exclude<ItchSignInError, 'other'>, string> = {
  port: 'itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key.',
  denied: 'You didn’t allow GRID on itch.io, so nothing changed. Try again, or sign in with an API key.',
  timeout: 'GRID stopped waiting after 5 minutes without hearing from the browser. Try again, or sign in with an API key.',
  net: 'Couldn’t finish signing in: GRID couldn’t reach itch.io. Check the connection and try again.',
  toolfail: 'Couldn’t install butler, which itch.io sign-in needs: the download didn’t match its checksum, so GRID deleted it. Try again.',
};

export function itchTvErrorLine(kind: ItchSignInError, message: string): string {
  if (kind !== 'other') return ITCH_TV_ERRORS[kind];
  const m = message.trim().replace(/^Couldn’t sign in to itch\.io: /, '');
  return m === '' ? 'Couldn’t sign in to itch.io. Try again, or sign in with an API key.' : `Couldn’t sign in to itch.io: ${m}`;
}

export const ITCH_USE_KEY_TV = 'Use an API key instead';
export const ITCH_USE_KEY_SUB = 'Make a key on itch.io on any device, then type it here with the on-screen keyboard';
export const ITCH_MAIN_SUMMARY = 'Opens itch.io in the web browser';
export const ITCH_EXPIRED_NOTE = 'Your itch.io login expired. Sign in again to see new games, install and update. Installed games still play.';
export const ITCH_KEEPS_LOGIN = 'butler keeps the login in GRID’s data folder';

/** What a row on the itch.io page does. */
export type ItchAct = 'key' | 'tool' | 'folder' | 'library' | 'refresh' | 'disconnect';

export type ItchRow =
  | { kind: 'note'; key: string; text: string; warn?: boolean }
  | { kind: 'info'; key: string; label: string; sub?: string; value: string }
  | { kind: 'row'; key: string; label: string; sub?: string; value?: string; warn?: boolean; danger?: boolean; busy?: boolean; act: ItchAct };

/**
 * The page's rows (prototype `titPage`): not connected, the lede, the error
 * (if any), Use an API key instead, Store tool and License; login expired,
 * the warning, the sign-in rows, then the connected rows; connected,
 * Account, Signed in with, Games you own, Not shown, Store tool (or its
 * Install / Try again row), License, Install folder, Show in Library,
 * Refresh games and Disconnect….
 */
export function itchPageRows(st: StoreStatus, o: { error: ItchSignInError | null; errorMessage: string; owned: string }): ItchRow[] {
  const R: ItchRow[] = [];
  const t = st.tool;
  const license: ItchRow = { kind: 'info', key: 'license', label: 'License', sub: st.tool.source_url.replace(/^https?:\/\//, ''), value: `butler · ${t.license || 'MIT'}` };
  if (st.connection !== 'connected') {
    if (st.connection === 'expired') R.push({ kind: 'note', key: 'expired', text: ITCH_EXPIRED_NOTE, warn: true });
    else R.push({ kind: 'note', key: 'lede', text: itchNotConnectedLede(st) });
    if (o.error !== null) R.push({ kind: 'note', key: 'error', text: itchTvErrorLine(o.error, o.errorMessage), warn: true });
    R.push({ kind: 'row', key: 'usekey', label: ITCH_USE_KEY_TV, sub: ITCH_USE_KEY_SUB, act: 'key' });
    R.push({
      kind: 'info',
      key: 'tool-off',
      label: 'Store tool',
      value: t.state === 'installed' ? `butler ${t.version} · installed` : t.state === 'installing' ? 'Installing butler…' : `Installs when you connect · ${toolSize(t.size_bytes)}`,
    });
    R.push(license);
    if (st.connection === 'not_connected') return R;
  }
  R.push({ kind: 'info', key: 'account', label: 'Account', value: st.username });
  const via = st.itch?.signed_in_with ?? '';
  if (via !== '') R.push({ kind: 'info', key: 'via', label: 'Signed in with', sub: ITCH_KEEPS_LOGIN, value: via === 'api_key' ? 'An API key' : 'itch.io in the browser' });
  R.push({ kind: 'info', key: 'owned', label: 'Games you own', value: o.owned });
  const hidden = itchNotShownLine(st);
  const h = st.itch?.hidden;
  if (hidden !== null && h) R.push({ kind: 'info', key: 'hidden', label: 'Not shown', sub: hidden, value: String(h.browser + h.macos_only + h.not_game) });
  if (t.state === 'installed') {
    // Shown once: the expired page already listed it with the sign-in rows.
    if (st.connection === 'connected') R.push({ kind: 'info', key: 'tool', label: 'Store tool', value: `butler ${t.version} · installed` });
  } else if (t.state === 'failed') {
    R.push({ kind: 'row', key: 'tool', label: 'Couldn’t install butler', sub: 'The download didn’t match its checksum, so GRID deleted it', value: 'Try again', warn: true, act: 'tool' });
  } else {
    R.push({ kind: 'row', key: 'tool', label: 'Store tool', sub: t.state === 'installing' ? 'Installing…' : `Not installed · ${toolSize(t.size_bytes)}`, value: 'Install', warn: true, busy: t.state === 'installing', act: 'tool' });
  }
  if (st.connection === 'connected') R.push(license);
  R.push({ kind: 'row', key: 'folder', label: 'Install folder', sub: 'New itch.io installs go here', value: st.install_dir, act: 'folder' });
  if (st.connection === 'connected') R.push({ kind: 'row', key: 'library', label: 'Show in Library', act: 'library' });
  R.push({ kind: 'row', key: 'refresh', label: 'Refresh games', act: 'refresh' });
  R.push({ kind: 'row', key: 'disconnect', label: 'Disconnect…', danger: true, act: 'disconnect' });
  return R;
}

/** The line under the title: "Signed in as **sam-plays**", "Not signed in · 3 games installed here", "Not signed in". */
export function itchPageSub(st: StoreStatus): { text: string; bold: string } {
  if (st.connection !== 'not_connected') return { text: 'Signed in as ', bold: st.username };
  const n = st.installed_count;
  return { text: n > 0 ? `Not signed in · ${n} ${n === 1 ? 'game' : 'games'} installed here` : 'Not signed in', bold: '' };
}

/** The main button (Start): none when connected; "Try again" after a failed attempt, except port busy. */
export function itchMainLabel(st: StoreStatus, error: ItchSignInError | null): string | null {
  if (st.connection === 'connected') return null;
  return error !== null && error !== 'port' ? 'Try again' : 'Sign in with itch.io';
}

/** The Disconnect confirm (ItchStore's words). */
export function itchDisconnectBox(st: StoreStatus): { title: string; body: string; ok: string } {
  const c = itchDisconnectConfirm(st);
  return { title: c.bold, body: c.rest, ok: 'Disconnect' };
}

// ── Cards ───────────────────────────────────────────────────────────────

export type TvCard = { text: string; sub?: string; error?: boolean };

export const ITCH_OPENING_CARD: TvCard = { text: 'Opening itch.io in the browser…', sub: 'It opens over TV mode.' };
export const ITCH_CANCELLED_CARD: TvCard = { text: 'itch.io sign-in cancelled' };
export const ITCH_PORT_CARD: TvCard = { text: 'itch.io sign-in can’t start', sub: 'Port 41275 is in use by another app.', error: true };

const FAIL_SUBS: Record<Exclude<ItchSignInError, 'port' | 'other'>, string> = {
  denied: 'GRID wasn’t allowed on itch.io.',
  timeout: 'Nothing came back from the browser in 5 minutes.',
  net: 'itch.io didn’t answer.',
  toolfail: 'Its download didn’t match its checksum.',
};

/** The card a failed browser sign-in raises (it offers Try again); `null` for port busy, which has its own. */
export function itchFailCard(kind: ItchSignInError, message: string): TvCard | null {
  const c = itchSignInCard(kind);
  if (c === null) return null;
  const sub = kind === 'other' || kind === 'port' ? message.trim() || undefined : FAIL_SUBS[kind];
  return { text: c.text, ...(sub ? { sub } : {}), error: true };
}

// ── The waiting page ────────────────────────────────────────────────────

export const ITCH_WAIT = {
  pageTitle: 'Sign in to itch.io',
  heading: 'Finish signing in on this computer’s browser',
  body: 'GRID opened itch.io in your web browser, over TV mode. Sign in there and allow GRID. This screen moves on by itself when you’re done.',
  note: 'The browser needs a mouse and keyboard. No mouse or keyboard nearby? Use an API key instead: you type it here with the on-screen keyboard.',
  spin: 'Waiting for the browser…',
  cancel: 'Cancel',
} as const;

// ── The API key page ────────────────────────────────────────────────────

export const ITCH_KEY_TV = {
  title: 'itch.io API key',
  sub: 'Make one on itch.io, on any device: Settings › API keys › Generate new API key. Then enter it here.',
  row: 'API key',
  rowSub: 'butler keeps it in GRID’s data folder. Disconnect deletes it.',
  notSet: 'Not set',
  keyboard: 'itch.io API key',
  connect: 'Connect',
  connecting: 'Connecting…',
  emptyWhy: 'Enter your API key first.',
  busyWhy: 'GRID is checking the key with itch.io.',
  checking: 'Checking the key with itch.io…',
} as const;

export const ITCH_KEY_TV_ERRORS: Record<ItchKeyError, string> = {
  bad: 'itch.io didn’t accept that key. Check that you entered all of it, or make a new one.',
  net: 'Couldn’t reach itch.io. Check the connection and try again.',
};

export const ITCH_KEY_CARDS: Record<ItchKeyError, TvCard> = {
  bad: { text: 'itch.io didn’t accept that key', sub: 'Check that you entered all of it, or make a new one.', error: true },
  net: { text: 'Couldn’t reach itch.io', sub: 'Check the connection and try again.', error: true },
};

/** The masked key: dots, then its last four characters (designer decision 5); "Not set" while empty. */
export function itchKeyShown(tail: string, length: number): string {
  if (length === 0) return ITCH_KEY_TV.notSet;
  return `••••••••${tail.slice(-4)}`;
}

/** The key page's main button: Connect, disabled while empty or checking. */
export function itchKeyMain(busy: boolean, hasKey: boolean): { label: string; disabled: boolean; why?: string } {
  if (busy) return { label: ITCH_KEY_TV.connecting, disabled: true, why: ITCH_KEY_TV.busyWhy };
  if (!hasKey) return { label: ITCH_KEY_TV.connect, disabled: true, why: ITCH_KEY_TV.emptyWhy };
  return { label: ITCH_KEY_TV.connect, disabled: false };
}

/** The note under the key row: checking, or why the key didn't work. */
export function itchKeyNote(busy: boolean, error: ItchKeyError | null): { text: string; warn: boolean } | null {
  if (busy) return { text: ITCH_KEY_TV.checking, warn: false };
  if (error !== null) return { text: ITCH_KEY_TV_ERRORS[error], warn: true };
  return null;
}

// ── The install page: Build ─────────────────────────────────────────────

export type ItchBuildChoice =
  | { kind: 'radio'; id: string; label: string; recommended: boolean; sub: string; on: boolean }
  | { kind: 'single'; label: string; sub: string; value: string };

/**
 * The Build rows (prototype `sInstallPage` for itch.io): one radio per build
 * ("Linux build · runs natively · recommended", "file · v1.2 · 180 MB · setup
 * program"), or one info row when there is a single build ("file · v1.3 ·
 * setup program", its size as the value).
 */
export function itchBuildChoices(opts: StoreInstallOptions, chosenId: string): ItchBuildChoice[] {
  const vs = opts.versions;
  if (vs.length === 1) {
    const v = vs[0];
    const s = itchBuildSub(v);
    const meta = [v.version?.trim() ? `v${v.version.trim()}` : '', v.setup ? 'setup program' : ''].filter((p) => p !== '');
    return [{ kind: 'single', label: itchBuildTitle(v), sub: [s.file, ...meta].filter((p) => p !== '').join(' · '), value: sizeGb(v.download_bytes) }];
  }
  return vs.map((v, i) => {
    const id = v.upload_id ?? String(i);
    const s = itchBuildSub(v);
    return { kind: 'radio', id, label: itchBuildTitle(v), recommended: v.recommended, sub: `${s.file}${s.meta}`, on: id === chosenId };
  });
}

export { ITCH_BUILD_NOTE };

/** The setup-program note: TV mode runs it silently only (TVStores decision 24). */
export function itchSetupNoteTv(compat: string): string {
  return `This build is a setup program. GRID downloads it, then runs it silently under ${compat || 'Proton'} and adds the game when it finishes. If it can’t run silently, the install stops and says why; the downloaded setup program is kept.`;
}

/** Whether a choice's build is a setup program. */
export function isSetupBuild(v: StoreVersionOption | null | undefined): boolean {
  return v?.setup === true;
}

// ── The game page ───────────────────────────────────────────────────────

/** A bold first part before " · " ("**Linux build** · runs natively"). */
function boldHead(title: string): Seg[] {
  const i = title.indexOf(' · ');
  return i < 0 ? [{ text: title, b: true }] : [{ text: title.slice(0, i), b: true }, { text: title.slice(i) }];
}

/**
 * The left column's build lines (prototype `sdetails` for itch.io):
 * installed, "Runs natively · **Linux build**" or "**Windows build** · runs
 * with Proton" and "Installed with its setup program"; not installed, the
 * default build's line ("**Linux build** · runs natively") and "3 builds to
 * choose from".
 */
export function itchRunLines(game: StoreGame, builds: ItchBuildsInfo | null): { key: string; segs: Seg[] }[] {
  if (game.installed) {
    const out = [
      {
        key: 'runs',
        segs: game.installed_platform === 'linux' ? [{ text: 'Runs natively · ' }, { text: 'Linux build', b: true }] : [{ text: 'Windows build', b: true }, { text: ' · runs with Proton' }],
      },
    ];
    if (game.via_installer) out.push({ key: 'setup', segs: [{ text: 'Installed with its setup program' }] });
    return out;
  }
  const title = builds?.title ?? (game.platforms.includes('linux') ? 'Linux build · runs natively' : 'Windows build · runs with Proton');
  const out = [{ key: 'runs', segs: boldHead(title) }];
  if (builds && builds.count > 1) out.push({ key: 'builds', segs: [{ text: `${builds.count} builds to choose from` }] });
  return out;
}

/** Overview's Build fact: the installed build's file, else the default build's (`''`: none). */
export function itchBuildFact(game: StoreGame, defaultFile: string): string {
  return (game.installed ? (game.build_file ?? '') : defaultFile).trim();
}

// ── Downloads: a setup program with no silent mode ──────────────────────

const NO_SILENT = /no silent mode/i;

/**
 * An itch.io row whose setup program has no silent mode, so TV mode (which
 * installs silently only) stopped and kept it: the backend's
 * `installer_silent_failed` with that reason.
 */
export function isItchNoSilent(e: DownloadEntry): boolean {
  return isItchGameRow(e) && e.status === 'failed' && e.failure?.code === 'installer_silent_failed' && NO_SILENT.test(e.failure.reason ?? '');
}

export const ITCH_NO_SILENT_LINE = 'Failed · This setup program has no silent mode, and TV mode installs silently only. The setup program was kept.';
export const ITCH_NO_SILENT_SUB = 'itch.io · This setup program has no silent mode, and TV mode installs silently only.';

/** The card when it fails: no Retry (it would fail the same way). */
export function itchNoSilentCard(title: string): TvCard {
  return { text: `Couldn’t install ${title} silently`, sub: 'Its setup program has no silent mode.', error: true };
}

/** Delete setup program asks first (the prototype's `sDeleteInstaller` words for a store row). */
export function itchDeleteSetupWords(title: string): { title: string; body: string; ok: string } {
  return { title: `Delete ${title}’s installer?`, body: 'The installer file and its parts are deleted from this computer. This can’t be undone.', ok: 'Delete installer' };
}
