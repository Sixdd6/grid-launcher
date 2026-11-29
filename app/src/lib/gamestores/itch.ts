// itch.io's own words and rules (ItchStore README; prototype `itch.js`), for
// the desktop and TV mode alike. Pure: the itch.io card's sign-in part (the
// browser wait, the API key form, the errors), its rows, the Build choice in
// the install dialog, the build lines in Details and the setup-program lines
// in Downloads. Everything the other stores share stays in their modules;
// those call in here for itch.io.
import type { DownloadEntry, ItchLoginCode, StoreGame, StoreInstallOptions, StoreStatus, StoreVersionOption } from '../api';
import type { StoreCard } from './notices';
import { plural, sizeGb, toolSize } from './text';

// ── The itch.io card: sign-in ───────────────────────────────────────────

/** What went wrong with a browser sign-in, as the card words it. */
export type ItchSignInError = 'port' | 'denied' | 'timeout' | 'net' | 'toolfail' | 'other';

/** The card's red line for each sign-in error (`other` shows the backend's own reason). */
export const ITCH_SIGNIN_ERRORS: Record<Exclude<ItchSignInError, 'other'>, string> = {
  port: 'itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key.',
  denied: 'You didn’t allow GRID on itch.io, so nothing changed. Try again, or sign in with an API key.',
  timeout: 'GRID stopped waiting after 5 minutes without hearing from your browser. Try again, or sign in with an API key.',
  net: 'Couldn’t finish signing in: GRID couldn’t reach itch.io. Check your connection and try again.',
  toolfail: 'Couldn’t install butler, which itch.io sign-in needs: the download didn’t match its checksum, so GRID deleted it. Try again.',
};

/** The error card each failed browser sign-in raises (port busy has none: nothing opened). */
const SIGNIN_CARDS: Record<Exclude<ItchSignInError, 'port'>, string> = {
  denied: 'itch.io sign-in was denied',
  timeout: 'Stopped waiting for itch.io sign-in',
  net: 'Couldn’t sign in to itch.io',
  toolfail: 'Couldn’t install butler',
  other: 'Couldn’t sign in to itch.io',
};

const NETWORK = /reach|network|internet|connection|dns|timed? ?out connecting|offline/i;

/** The card's error for each backend code (`store-login`'s `code`, a refused command's `code`). */
const SIGNIN_CODES: Partial<Record<ItchLoginCode, ItchSignInError>> = {
  port_busy: 'port',
  denied: 'denied',
  timed_out: 'timeout',
  network: 'net',
  butler_failed: 'toolfail',
  other: 'other',
};

/**
 * A refused itch.io command's words and code. The backend rejects with
 * `{code, message}` (`ItchLoginError`); an `Error` or text has no code.
 */
export function itchLoginErrorOf(err: unknown): { message: string; code: string } {
  if (typeof err === 'string') return { message: err, code: '' };
  const o = (err ?? {}) as { message?: unknown; code?: unknown };
  return {
    message: typeof o.message === 'string' ? o.message : String(err),
    code: typeof o.code === 'string' ? o.code : '',
  };
}

/**
 * Which sign-in error a failure is: the backend's `code` when it sends one
 * it knows, else (an older backend) its words: port 41275, a refusal on
 * itch.io, the wait running out, the network, or butler's download.
 * `toolFailed` is the status's tool state at the time.
 */
export function itchSignInError(message: string, toolFailed = false, code = ''): ItchSignInError {
  const known = SIGNIN_CODES[code as ItchLoginCode];
  if (known) return known;
  const m = message.trim();
  if (/port 41275|another app is using it/i.test(m)) return 'port';
  if (/cancelled the itch\.io sign-in|didn’t allow|didn't allow|access_denied|denied/i.test(m)) return 'denied';
  if (/took too long|stopped waiting|timed out/i.test(m) && !/reach/i.test(m)) return 'timeout';
  if (toolFailed || /checksum|sha-?256|butler isn't installed|couldn’t install butler|couldn't install butler/i.test(m)) return 'toolfail';
  if (NETWORK.test(m)) return 'net';
  return 'other';
}

/** The card's red line for an error (the backend's reason for `other`). */
export function itchSignInErrorLine(kind: ItchSignInError, message: string): string {
  if (kind !== 'other') return ITCH_SIGNIN_ERRORS[kind];
  const m = message.trim();
  return m === '' ? 'Couldn’t sign in to itch.io. Try again, or sign in with an API key.' : m;
}

/** The error card a failed browser sign-in raises, with Try again; `null` for port busy (the card says it at once). */
export function itchSignInCard(kind: ItchSignInError): StoreCard | null {
  if (kind === 'port') return null;
  return { text: SIGNIN_CARDS[kind], error: true, action: { kind: 'try_again' } };
}

/** The card's primary button: "Try again" after a failed attempt, except port busy. */
export function itchStartLabel(error: ItchSignInError | null): string {
  return error !== null && error !== 'port' ? 'Try again' : 'Sign in with itch.io';
}

export const ITCH_SIGN_IN = 'Sign in with itch.io';
export const ITCH_USE_KEY = 'Use an API key instead';
export const ITCH_OPENING = 'Opening itch.io in your browser…';
export const ITCH_SIGNING_IN = 'Signing in…';

export const ITCH_WAIT = {
  title: 'Waiting for your browser',
  body: 'GRID opened itch.io in your browser. Sign in there and allow GRID; this card updates on its own.',
  cancel: 'Cancel',
} as const;

/** The not-connected card's lede (the lede hides while the browser step or the key form shows). */
export function itchNotConnectedLede(status: StoreStatus): string {
  return `Sign in to itch.io to see the games you own in the Library and install them. GRID installs with butler (itch.io’s own tool, ${
    status.tool.license || 'MIT'
  }, ${toolSize(status.tool.size_bytes)}), which it downloads when you connect. Browser games (HTML5, Flash) and pages that aren’t games don’t show.`;
}

/**
 * butler's line inside the waiting box while it isn't installed yet:
 * "Installing butler (11 MB) meanwhile · 40%" with a bar, then "butler 15.32.0
 * · installed". `null` when butler was installed before the sign-in started.
 */
export function itchWaitToolLine(status: StoreStatus, toolWasMissing: boolean): { text: string; pct: number | null } | null {
  const t = status.tool;
  if (t.state === 'installing') {
    const pct = t.total > 0 ? Math.min(100, Math.round((t.done * 100) / t.total)) : 0;
    return { text: `Installing butler (${toolSize(t.size_bytes)}) meanwhile · ${pct}%`, pct };
  }
  if (t.state === 'installed' && toolWasMissing) return { text: `butler ${t.version} · installed`, pct: null };
  return null;
}

// ── The itch.io card: the API key form ──────────────────────────────────

export const ITCH_KEY = {
  title: 'itch.io API key',
  help: 'Make one on itch.io: Settings › API keys › Generate new API key. Copy it, then paste it here.',
  placeholder: 'Paste your API key',
  keeper: 'butler keeps it in its own files in GRID’s data folder. Disconnect deletes them.',
  connect: 'Connect',
  connecting: 'Connecting…',
  checking: 'Checking the key with itch.io…',
  browser: 'Sign in with itch.io instead',
} as const;

export type ItchKeyError = 'bad' | 'net';

export const ITCH_KEY_ERRORS: Record<ItchKeyError, string> = {
  bad: 'itch.io didn’t accept that key. Check that you copied all of it, or make a new one.',
  net: 'Couldn’t reach itch.io. Check your connection and try again.',
};

/**
 * Which key error a refused `itch_login_api_key` is: the network, else a key
 * itch.io didn't take. The backend's `code` first (`key_network` /
 * `network`, `key_rejected`), else its words.
 */
export function itchKeyError(message: string, code = ''): ItchKeyError {
  if (code === 'key_network' || code === 'network') return 'net';
  if (code === 'key_rejected') return 'bad';
  return NETWORK.test(message) ? 'net' : 'bad';
}

// ── The itch.io card: header, rows, Disconnect ──────────────────────────

export type ItchPill = { text: string; tone: 'ok' | 'warn' | 'off' | 'busy' };

/** Connected / Login expired / Not connected, and "Signing in…" (with a spinner) while the browser step runs. */
export function itchPill(status: StoreStatus, waiting: boolean): ItchPill {
  if (status.connection === 'connected') return { text: 'Connected', tone: 'ok' };
  if (status.connection === 'expired') return { text: 'Login expired', tone: 'warn' };
  if (waiting) return { text: ITCH_SIGNING_IN, tone: 'busy' };
  return { text: 'Not connected', tone: 'off' };
}

/** "Signed in as sam-plays", "Not signed in · 3 games installed here", "Not signed in". */
export function itchAccountLine(status: StoreStatus): string {
  if (status.connection !== 'not_connected') return `Signed in as ${status.username}`;
  return status.installed_count > 0 ? `Not signed in · ${plural(status.installed_count, 'game')} installed here` : 'Not signed in';
}

/** "itch.io in your browser · butler keeps …" / "An API key · …", or `null` when the backend doesn't say. */
export function itchSignedInWith(status: StoreStatus): string | null {
  const via = status.itch?.signed_in_with ?? '';
  if (via === '') return null;
  return `${via === 'api_key' ? 'An API key' : 'itch.io in your browser'} · butler keeps the login in GRID’s data folder`;
}

/** How many entries itch.io lists that GRID hides (the "4 not shown" chip). */
export function itchHiddenCount(status: StoreStatus): number {
  const h = status.itch?.hidden;
  return h ? h.browser + h.macos_only + h.not_game : 0;
}

/**
 * The card's Not shown row: "2 browser games (HTML5 or Flash), 1 macOS-only
 * game, 1 page that isn’t a game. GRID lists only games it can install.",
 * or `null` when nothing is hidden (or the backend doesn't say).
 */
export function itchNotShownLine(status: StoreStatus): string | null {
  const h = status.itch?.hidden;
  if (!h || itchHiddenCount(status) === 0) return null;
  const parts: string[] = [];
  if (h.browser > 0) parts.push(`${plural(h.browser, 'browser game')} (HTML5 or Flash)`);
  if (h.macos_only > 0) parts.push(plural(h.macos_only, 'macOS-only game'));
  if (h.not_game > 0) parts.push(h.not_game === 1 ? '1 page that isn’t a game' : `${h.not_game} pages that aren’t games`);
  return `${parts.join(', ')}. GRID lists only games it can install.`;
}

/** The Available view's chip ("4 not shown"), or `null` when nothing is hidden. */
export function itchHiddenChip(status: StoreStatus): { text: string; title: string } | null {
  const n = itchHiddenCount(status);
  if (n === 0) return null;
  return {
    text: `${n} not shown`,
    title: 'Browser games (HTML5, Flash), macOS-only games and pages that aren’t games don’t show. Settings › Game stores lists them.',
  };
}

/** The inline Disconnect confirm. */
export function itchDisconnectConfirm(status: StoreStatus): { bold: string; rest: string } {
  const n = status.installed_count;
  const stay = n > 0 ? ` The ${plural(n, 'installed game')} ${n === 1 ? 'stays' : 'stay'} and still play; they can’t install or update until you connect again.` : '';
  return {
    bold: 'Disconnect itch.io?',
    rest: `GRID signs butler out of itch.io and deletes butler and its files, your itch.io login with them, from this computer.${stay}`,
  };
}

export const ITCH_DISCONNECTED = 'itch.io disconnected. Its login and butler were deleted; installed games stay.';

/** The welcome's itch.io row. */
export const ITCH_WELCOME_SUB = 'Sign in on itch.io in your browser, or use an API key.';

// ── The install dialog: Build ───────────────────────────────────────────

/**
 * One Build choice: its id, the bold line, the line under it (`file` in code
 * type, then `meta`: " · v1.2 · 180 MB · setup program"), and whether it is
 * the default.
 */
export type ItchBuildRow = { id: string; title: string; file: string; meta: string; recommended: boolean; platform: StoreVersionOption['platform'] };

export const ITCH_BUILD_NOTE = 'Soundtracks, art books and other files that aren’t the game aren’t listed.';

/**
 * A build's bold line: "Linux build · runs natively" (or the build's own
 * name, "Linux build (32-bit) · runs natively", when itch.io gives it one),
 * "Windows build · runs with Proton" (the backend's note), or on Windows
 * "Windows build · runs natively".
 */
export function itchBuildTitle(v: StoreVersionOption): string {
  if (v.platform === 'windows') return v.note?.trim() || 'Windows build · runs natively';
  const label = (v.label ?? '').trim();
  const file = (v.file_name ?? '').trim();
  const own = file !== '' && label !== '' && label !== file ? label : 'Linux build';
  return `${own} · runs natively`;
}

/** The line under it: the file name, then its version, size and "· setup program". */
export function itchBuildSub(v: StoreVersionOption): { file: string; meta: string } {
  const file = (v.file_name ?? '').trim() || (v.label ?? '').trim();
  const rest = [v.version?.trim() ? `v${v.version.trim()}` : '', sizeGb(v.download_bytes), v.setup ? 'setup program' : ''].filter((p) => p !== '');
  return { file, meta: rest.map((p) => ` · ${p}`).join('') };
}

/** The Build radios (or the single box when there is one), in the backend's order (the default first). */
export function itchBuildRows(opts: StoreInstallOptions): ItchBuildRow[] {
  return opts.versions.map((v, i) => ({
    id: v.upload_id ?? String(i),
    title: itchBuildTitle(v),
    ...itchBuildSub(v),
    recommended: v.recommended,
    platform: v.platform,
  }));
}

/** The upload the dialog starts on: the recommended one, else the first. */
export function itchDefaultBuild(opts: StoreInstallOptions): StoreVersionOption | null {
  return opts.versions.find((v) => v.recommended) ?? opts.versions[0] ?? null;
}

/** The version a choice names (its upload id), else the default. */
export function itchChosenBuild(opts: StoreInstallOptions, uploadId: string): StoreVersionOption | null {
  return opts.versions.find((v) => (v.upload_id ?? '') === uploadId && uploadId !== '') ?? itchDefaultBuild(opts);
}

/** The grey note when the chosen build is a setup program. */
export function itchSetupNote(compat: string): string {
  return `This build is a setup program. GRID downloads it, then runs it silently under ${compat || 'Proton'} and adds the game when it finishes. If it can’t run silently, its setup window opens: finish it there and GRID adds the game when it closes.`;
}

// ── Details ─────────────────────────────────────────────────────────────

/** What Details knows about a game's builds before it is installed (from the install options). */
export type ItchBuildsInfo = { title: string; count: number };

export function itchBuildsInfo(opts: StoreInstallOptions): ItchBuildsInfo | null {
  const d = itchDefaultBuild(opts);
  return d ? { title: itchBuildTitle(d), count: opts.versions.length } : null;
}

/**
 * The runs line: "Runs natively · Linux build" / "Windows build · runs with
 * Proton" (installed), else the default build's words, plus "· 3 builds to
 * choose from" when there are several (`builds` once the options are read).
 */
export function itchRunsLine(game: StoreGame, builds: ItchBuildsInfo | null): string {
  if (game.installed) return game.installed_platform === 'linux' ? 'Runs natively · Linux build' : 'Windows build · runs with Proton';
  if (builds !== null) return builds.title + (builds.count > 1 ? ` · ${builds.count} builds to choose from` : '');
  return game.platforms.includes('linux') ? 'Linux build · runs natively' : 'Windows build · runs with Proton';
}

export const ITCH_SETUP_RAN = 'Installed with its setup program';

/** Game Settings' Executable help for an itch.io game. */
export function itchExecutableHelp(game: StoreGame): string {
  return game.via_installer
    ? 'Found by GRID after the setup program ran. Picking another one makes it your choice; updates won’t change it.'
    : 'Picked by butler from the game’s files. Picking another one makes it your choice; updates won’t change it.';
}

// ── Downloads ───────────────────────────────────────────────────────────

/** Whether a Downloads row is an itch.io game's (not butler's own Store tool row). */
export function isItchGameRow(e: DownloadEntry): boolean {
  return e.job === 'store' && e.kind !== 'store_tool' && e.source_id.startsWith('itch:');
}

const NO_SILENT = /no silent mode/i;

/**
 * An itch.io row whose setup program has no silent mode, so TV mode (which
 * installs silently only) stopped and kept it: the backend's
 * `installer_silent_failed` with the `no_silent_mode` reason code (its
 * words, for a row without a code).
 */
export function isItchNoSilent(e: DownloadEntry): boolean {
  if (!isItchGameRow(e) || e.status !== 'failed' || e.failure?.code !== 'installer_silent_failed') return false;
  const code = e.failure.reason_code ?? null;
  return code !== null ? code === 'no_silent_mode' : NO_SILENT.test(e.failure.reason ?? '');
}

export const ITCH_NO_SILENT_LINE = 'Failed · This setup program has no silent mode, and TV mode installs silently only. The setup program was kept.';

/** An itch.io row's line where it differs from the other stores', else `null`. */
export function itchEntryLine(e: DownloadEntry, pct: number): string | null {
  if (!isItchGameRow(e)) return null;
  // Failed in TV mode, seen on the desktop: the same words.
  if (isItchNoSilent(e)) return ITCH_NO_SILENT_LINE;
  if (e.status === 'completed' && e.kind === 'store_install' && (e.phase === 'installer_silent' || e.phase === 'installer_wizard')) {
    return 'Installed · ran its setup program';
  }
  if (e.status !== 'downloading' && e.status !== 'installing') return null;
  if (e.phase === 'installer_silent') return `Running the setup program silently · ${pct}%`;
  return null;
}

/** The card when an itch.io setup program couldn't run silently and its window opened. */
export function itchWizardCard(title: string): StoreCard {
  return {
    text: `The ${title} setup program couldn’t run silently, so its setup window opened. Finish it there; GRID adds the game when it closes.`,
    error: false,
    action: null,
  };
}
