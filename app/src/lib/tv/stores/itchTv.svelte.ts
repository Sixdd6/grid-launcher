// itch.io's sign-in in TV mode (TVItchStore README § Settings › Game stores ›
// itch.io, § Finish signing in, § itch.io API key; prototype `titStart`,
// `ACT.titWait*`, `titConnected`). Sign in with itch.io opens itch.io in the
// web browser over TV mode and shows the waiting page until a `store-login`
// says how it ended; B or Cancel on that page stops waiting. Every way in
// (Connect itch.io…, Sign in again, the welcome's row) opens the itch.io
// page. The state outlives a screen (one screen is mounted at a time), so it
// lives here; the pages read it.
import { api, type StoreLoginEvent } from '../../api';
import { itchKeyError, itchLoginErrorOf, itchSignInError, type ItchKeyError } from '../../gamestores/itch';
import { connectedNotice } from '../../gamestores/notices';
import { clearLoginError, gameStores, setLoginError } from '../../stores/gameStores.svelte';
import { pushToast, TOAST_DURATION_MS } from '../../stores/toasts.svelte';
import { nav, popPage, pushPage, rememberFocus, showTab } from '../nav.svelte';
import { ITCH_COLS_FOLD, ITCH_COLS_KEY, ITCH_KEY_SWITCHED, ITCH_KEY_SWITCHED_TV_SUB, itchCanSwitchToKey } from '../../gamestores/itchCollections';
import { setRailGroupClosed } from '../../stores/uiSettings.svelte';
import { selectLibCols } from '../tabs/library/library.svelte';
import { tvStores } from './storeState.svelte';
import { ITCH_CANCELLED_CARD, ITCH_KEY_CARDS, ITCH_OPENING_CARD, ITCH_PORT_CARD, ITCH_WAIT, itchFailCard, type TvCard } from './itchWords';
import TvItchPage from './TvItchPage.svelte';
import TvItchWait from './TvItchWait.svelte';
import TvItchKeyPage from './TvItchKeyPage.svelte';

const state = $state<{
  /** The waiting page's id while it is open. */
  waitPage: number | null;
  /** butler wasn't installed when the sign-in started (the waiting page's butler line). */
  toolWasMissing: boolean;
  /** A pasted key is being checked. */
  keyBusy: boolean;
  keyError: ItchKeyError | null;
}>({ waitPage: null, toolWasMissing: false, keyBusy: false, keyError: null });

/** While a key is checked (and a moment after), its failed `store-login` raises no card: the key page says why. */
let keyCheck = false;
/** The wait ended on purpose (Use an API key instead, or an outcome): the page's closing doesn't cancel. */
let waitSettled = false;
/** Sign in with itch.io was pressed and the waiting page isn't up yet. */
let starting = false;
/** A key is replacing a browser sign-in: its `store-login` says "itch.io now uses your API key". */
let keySwitch = false;

/** The Collections row's focus key in the Library's rail. */
const COLS_ROW = `r-${ITCH_COLS_KEY}`;

/** Show (the "itch.io now uses your API key" card): Library › itch.io › Collections, its folder open. */
export function showItchCollectionsTv(): void {
  setRailGroupClosed('itch', false);
  setRailGroupClosed(ITCH_COLS_FOLD, false);
  selectLibCols(ITCH_COLS_KEY);
  rememberFocus('tab:library', COLS_ROW);
  void showTab('library', { again: true });
}

export const itchTv = {
  get toolWasMissing(): boolean {
    return state.toolWasMissing;
  },
  get keyBusy(): boolean {
    return state.keyBusy;
  },
  get keyError(): ItchKeyError | null {
    return state.keyError;
  },
  /** The waiting page is open, or a key is being checked: butler's download shows there, not as a card. */
  get signingIn(): boolean {
    return starting || state.waitPage !== null || state.keyBusy;
  },
};

function show(c: TvCard, action?: { label: string; run: () => void }): void {
  pushToast(c.text, c.error ? 'error' : 'success', TOAST_DURATION_MS, { ...(c.sub ? { sub: c.sub } : {}), ...(action ? { action } : {}) });
}

/** The itch.io page, unless it is already on top (Connect itch.io…, Sign in again, the welcome's row). */
export function openItchPage(): void {
  if (nav.topPage?.component === TvItchPage) return;
  void pushPage({ title: 'itch.io', component: TvItchPage, props: {} });
}

/**
 * Sign in with itch.io (Start, or Try again): port 41275 busy stops here
 * with its card and the page's note; otherwise the browser opens over TV
 * mode and the waiting page shows.
 */
export async function startItchSignIn(): Promise<void> {
  if (state.waitPage !== null || starting) return;
  clearLoginError('itch');
  const missing = gameStores.status('itch')?.tool.state !== 'installed';
  starting = true;
  waitSettled = false;
  try {
    await api.itchOpenLoginBrowser();
  } catch (err) {
    starting = false;
    // The backend rejects with `{code, message}`, not an Error.
    const why = itchLoginErrorOf(err);
    setLoginError('itch', why.message, why.code);
    if (itchSignInError(why.message, false, why.code) === 'port') show(ITCH_PORT_CARD);
    else show({ text: 'Couldn’t sign in to itch.io', sub: why.message, error: true });
    return;
  }
  state.toolWasMissing = missing;
  show(ITCH_OPENING_CARD);
  state.waitPage = await pushPage({ title: ITCH_WAIT.pageTitle, component: TvItchWait, props: {} });
  starting = false;
  // The outcome came while the page was opening: it closes at once.
  if (waitSettled) {
    const id = state.waitPage;
    if (nav.topPage?.id === id) await popPage();
    state.waitPage = null;
  }
}

/**
 * The waiting page left the screen. When it is gone from the pages (B, or
 * Cancel) and nothing settled it, GRID stops waiting for the browser.
 */
export function itchWaitGone(id: number | undefined): void {
  if (id === undefined || id !== state.waitPage) return;
  if (nav.pages.some((p) => p.id === id)) return; // covered, not closed
  state.waitPage = null;
  if (waitSettled) return;
  waitSettled = true;
  api.itchCancelLogin().catch(() => {});
  show(ITCH_CANCELLED_CARD);
}

/** Cancel on the waiting page: as B. */
export async function cancelItchWait(): Promise<void> {
  if (state.waitPage !== null && nav.topPage?.id === state.waitPage) await popPage();
}

/** Closes the waiting page without cancelling (an outcome arrived, or the key page takes over). */
async function settleWait(): Promise<void> {
  if (state.waitPage === null) {
    if (starting) waitSettled = true;
    return;
  }
  waitSettled = true;
  const id = state.waitPage;
  if (nav.topPage?.id === id) await popPage();
  state.waitPage = null;
}

/** Use an API key instead (the waiting page, or the itch.io page): GRID stops waiting silently, then the key page. */
export async function openItchKeyPage(): Promise<void> {
  if (state.waitPage !== null) {
    await settleWait();
    api.itchCancelLogin().catch(() => {});
  }
  state.keyError = null;
  void pushPage({ title: 'itch.io API key', component: TvItchKeyPage, props: {} });
}

/**
 * Connect on the key page: answers whether itch.io took the key. The key is
 * never kept; a refusal sets the page's note and raises its card.
 */
export async function connectItchKey(key: string): Promise<boolean> {
  if (state.keyBusy) return false;
  clearLoginError('itch');
  state.keyBusy = true;
  state.keyError = null;
  keyCheck = true;
  keySwitch = itchCanSwitchToKey(gameStores.status('itch'));
  // From the Collections note: back on Collections, which now lists the collections (designer decision 9).
  if (keySwitch && tvStores.colsKey !== null) rememberFocus('tab:library', COLS_ROW);
  try {
    await api.itchLoginApiKey(key);
    return true;
  } catch (err) {
    keySwitch = false;
    const why = itchLoginErrorOf(err);
    const k = itchKeyError(why.message, why.code);
    state.keyError = k;
    show(ITCH_KEY_CARDS[k]);
    return false;
  } finally {
    state.keyBusy = false;
    setTimeout(() => {
      keyCheck = false;
      clearLoginError('itch');
    }, 1500);
  }
}

/**
 * A `store-login` for itch.io: connected closes the waiting page and says so
 * ("Connected to itch.io as sam-plays"); a failed browser sign-in closes it
 * with its error card (Try again); a cancel from elsewhere closes it
 * quietly. A pasted key's outcome is the key page's.
 */
export function itchLoginEvent(e: StoreLoginEvent, wasExpired: boolean): void {
  if (e.outcome === 'connected' && keySwitch && e.via === 'api_key') {
    keySwitch = false;
    show({ text: ITCH_KEY_SWITCHED, sub: ITCH_KEY_SWITCHED_TV_SUB }, { label: 'Show', run: showItchCollectionsTv });
    return;
  }
  if (e.outcome === 'connected') {
    void settleWait();
    const c = connectedNotice('itch', e.username, wasExpired);
    show({ text: c.text });
    return;
  }
  if (e.outcome === 'failed') {
    if (keyCheck) return;
    void settleWait();
    const kind = itchSignInError(e.error, gameStores.status('itch')?.tool.state === 'failed', e.code ?? '');
    const c = itchFailCard(kind, e.error);
    if (c) show(c, { label: 'Try again', run: () => void startItchSignIn() });
    return;
  }
  // Cancelled: GRID's own Cancel already closed the page.
  if (state.waitPage !== null && !waitSettled) void settleWait();
}

/** Test-only. */
export function resetItchTvForTest(): void {
  state.waitPage = null;
  state.toolWasMissing = false;
  state.keyBusy = false;
  state.keyError = null;
  keyCheck = false;
  waitSettled = false;
  starting = false;
  keySwitch = false;
}
