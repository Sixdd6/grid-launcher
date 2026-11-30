<script lang="ts">
  // Settings › Game stores › itch.io (ItchStore README, "Settings › Game
  // stores › itch.io card"; prototype `itch.js` `itCard`, `itSignInHTML`).
  // itch.io has no login window: **Sign in with itch.io** opens itch.io in
  // the system browser and the card waits for it ("Waiting for your
  // browser", butler installing meanwhile), and **Use an API key instead**
  // opens a key form on the card. Errors stay on the card in red; the
  // browser step's also raise an error card (`ui.svelte.ts`). Every other
  // way in (Connect itch.io…, Sign in again…) opens Settings › Game stores
  // with this card scrolled into view and outlined (`focusStoreCard`).
  //
  // The key never sits in `$state`: the field is read once when Connect is
  // pressed, goes straight to the command, and is cleared after.
  //
  // Collections (ItchStore README § Collections › Switching to an API key):
  // a browser sign-in's "Signed in with" row has **Use an API key**, and the
  // Collections note's Use an API key opens the card with that form in place
  // above the connected rows, with one more line and Cancel. Accepted, the
  // card shows "Signed in with: An API key" and the card "itch.io now uses
  // your API key" · Show collections (`ui.svelte.ts`).
  import { untrack } from 'svelte';
  import { api, type StoreStatus } from '../api';
  import Icon from '../Icon.svelte';
  import { pickFolder } from '../pickers';
  import { ITCH_KEY_FOR_COLLECTIONS, ITCH_USE_KEY_SHORT, itchCanSwitchToKey } from '../gamestores/itchCollections';
  import StoreMark from '../gamestores/desktop/StoreMark.svelte';
  import { gameStores } from '../stores/gameStores.svelte';
  import { disconnectedNotice, refusedNotice } from '../gamestores/notices';
  import { expiredWarning, licenseLine, ownedLine, toolLine } from '../gamestores/settings';
  import {
    ITCH_KEY,
    ITCH_KEY_ERRORS,
    ITCH_USE_KEY,
    ITCH_WAIT,
    itchAccountLine,
    itchDisconnectConfirm,
    itchKeyError,
    itchNotConnectedLede,
    itchNotShownLine,
    itchPill,
    itchSignedInWith,
    itchSignInError,
    itchSignInErrorLine,
    itchStartLabel,
    itchWaitToolLine,
    type ItchKeyError,
  } from '../gamestores/itch';
  import {
    clearItchKeyForm,
    clearStoreCardFlash,
    installTool,
    setItchKeySwitching,
    itchCancelSignIn,
    itchSignInBrowser,
    itchSignInKey,
    refreshStore,
    showCard,
    showInLibrary,
    storeUi,
  } from '../gamestores/desktop/ui.svelte';

  let { status, active = true }: { status: StoreStatus; active?: boolean } = $props();

  let waiting = $derived(gameStores.waitingForBrowser('itch'));
  let on = $derived(status.connection !== 'not_connected');
  let expired = $derived(status.connection === 'expired');
  let pill = $derived(itchPill(status, waiting));
  let tool = $derived(toolLine(status));
  let lic = $derived(licenseLine(status));
  let via = $derived(itchSignedInWith(status));
  /** Connected with the browser: the key form switches the sign-in to an API key (collections need one). */
  let canSwitch = $derived(itchCanSwitchToKey(status));
  let hidden = $derived(itchNotShownLine(status));
  let now = $state(Math.floor(Date.now() / 1000));
  let owned = $derived(ownedLine(status, now));

  /** The key form is open (`keyBusy` while the key is checked). */
  let keyOpen = $state(false);
  let keyBusy = $state(false);
  let keyErr = $state<ItchKeyError | null>(null);
  let keyEmpty = $state(true);
  let keyField = $state<HTMLInputElement | null>(null);
  let confirming = $state(false);
  /** butler wasn't installed when the browser step started (the waiting box then shows it installing). */
  let toolWasMissing = $state(false);
  let article = $state<HTMLElement | null>(null);
  let flashing = $state(false);

  let loginError = $derived(gameStores.loginError('itch'));
  let loginCode = $derived(gameStores.loginCode('itch'));
  let signInError = $derived(loginError === '' ? null : itchSignInError(loginError, status.tool.state === 'failed', loginCode));

  $effect(() => {
    if (!active) confirming = false;
    now = Math.floor(Date.now() / 1000);
  });

  // A change of connection (connected either way, expired, disconnected):
  // the key form closes and forgets the key.
  let lastConnection = untrack(() => status.connection);
  $effect(() => {
    const now = status.connection;
    if (now !== lastConnection) untrack(closeKey);
    lastConnection = now;
  });

  // Collections › Use an API key: the form opens in place, focused.
  $effect(() => {
    if (!storeUi.itchKeyForm || !active) return;
    untrack(() => {
      clearItchKeyForm();
      if (canSwitch) void openKey();
    });
  });

  // Leaving the pane forgets a typed key.
  $effect(() => {
    if (!active) untrack(closeKey);
  });

  // Every other way in: scroll here and outline the card for a moment.
  $effect(() => {
    if (storeUi.flash !== 'itch' || !article || !active) return;
    article.scrollIntoView?.({ block: 'center' });
    flashing = true;
    const t = setTimeout(() => {
      flashing = false;
      clearStoreCardFlash();
    }, 1600);
    return () => clearTimeout(t);
  });

  function closeKey(): void {
    if (keyField) keyField.value = '';
    keyOpen = false;
    keyBusy = false;
    keyErr = null;
    keyEmpty = true;
  }

  async function startBrowser(): Promise<void> {
    closeKey();
    toolWasMissing = status.tool.state !== 'installed';
    await itchSignInBrowser();
  }

  async function openKey(): Promise<void> {
    if (waiting) await itchCancelSignIn();
    keyOpen = true;
    keyErr = null;
    queueMicrotask(() => keyField?.focus());
  }

  async function connectKey(): Promise<void> {
    const key = keyField?.value.trim() ?? '';
    if (keyBusy || key === '') return;
    keyBusy = true;
    keyErr = null;
    // Over a browser sign-in: the outcome's card is "itch.io now uses your API key".
    const switching = canSwitch;
    if (switching) setItchKeySwitching(true);
    const why = await itchSignInKey(key);
    keyBusy = false;
    if (why === null) closeKey();
    else {
      if (switching) setItchKeySwitching(false);
      keyErr = itchKeyError(why.message, why.code);
    }
  }

  async function changeFolder(): Promise<void> {
    const picked = await pickFolder('Install folder for itch.io games');
    if (!picked) return;
    try {
      await api.storeSetInstallDir('itch', picked);
    } catch (err) {
      showCard(refusedNotice('Couldn’t change the install folder', err instanceof Error ? err.message : String(err)));
    }
  }

  async function disconnect(): Promise<void> {
    confirming = false;
    try {
      await api.storeDisconnect('itch');
      closeKey();
      showCard(disconnectedNotice('itch'), 'itch');
    } catch (err) {
      showCard(refusedNotice('Couldn’t disconnect itch.io', err instanceof Error ? err.message : String(err)));
    }
  }
</script>

{#snippet keyForm(switching: boolean)}
    <div class="sub it-key" data-testid="itch-key-form">
      <h4>{ITCH_KEY.title}</h4>
      {#if switching}<p class="help" data-testid="itch-key-collections">{ITCH_KEY_FOR_COLLECTIONS}</p>{/if}
      <p class="help">{ITCH_KEY.help}</p>
      <div class="keyrow">
        <input
          bind:this={keyField}
          class="field"
          type="password"
          placeholder={ITCH_KEY.placeholder}
          autocomplete="off"
          aria-label="itch.io API key"
          data-testid="itch-key-field"
          disabled={keyBusy}
          oninput={(e) => {
            keyEmpty = (e.currentTarget as HTMLInputElement).value.trim() === '';
            keyErr = null;
          }}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              void connectKey();
            }
          }}
        />
      </div>
      <span class="help">{ITCH_KEY.keeper}</span>
      {#if keyBusy}
        <p class="g-note asking" data-testid="itch-key-checking"><span class="spin"></span> {ITCH_KEY.checking}</p>
      {:else if keyErr}
        <p class="errline" role="alert" data-testid="itch-key-error">{ITCH_KEY_ERRORS[keyErr]}</p>
      {/if}
      <div class="g-actions">
        <button class="g-btn" data-testid="itch-key-connect" disabled={keyBusy || keyEmpty} onclick={() => void connectKey()}
          >{keyBusy ? ITCH_KEY.connecting : ITCH_KEY.connect}</button
        >
        {#if switching}
          <button class="g-btn secondary" data-testid="itch-key-cancel" disabled={keyBusy} onclick={closeKey}>Cancel</button>
        {:else}
          <button class="g-btn secondary" data-testid="itch-key-browser" disabled={keyBusy} onclick={() => void startBrowser()}>{ITCH_KEY.browser}</button>
        {/if}
      </div>
    </div>
{/snippet}

{#snippet signInPart()}
  {#if keyOpen}
    {@render keyForm(false)}
  {:else if waiting}
    {@const tl = itchWaitToolLine(status, toolWasMissing)}
    <div class="it-wait" role="status" data-testid="itch-waiting">
      <span class="it-wait-h"><span class="spin"></span><b>{ITCH_WAIT.title}</b></span>
      <span>{ITCH_WAIT.body}</span>
      {#if tl}
        <span class="it-tool" data-testid="itch-waiting-tool">{tl.text}</span>
        {#if tl.pct !== null}<span class="bar wide"><b style:width={`${tl.pct}%`}></b></span>{/if}
      {/if}
    </div>
    <div class="g-actions">
      <button class="g-btn secondary" data-testid="itch-cancel" onclick={() => void itchCancelSignIn()}>{ITCH_WAIT.cancel}</button>
      <button class="g-btn secondary" data-testid="itch-use-key" onclick={() => void openKey()}>{ITCH_USE_KEY}</button>
    </div>
  {:else}
    {#if signInError}
      <p class="errline" role="alert" data-testid="itch-signin-error">{itchSignInErrorLine(signInError, loginError)}</p>
    {/if}
    <div class="g-actions">
      <button class="g-btn" data-testid="itch-sign-in" onclick={() => void startBrowser()}>{itchStartLabel(signInError)}</button>
      <button class="g-btn secondary" data-testid="itch-use-key" onclick={() => void openKey()}>{ITCH_USE_KEY}</button>
    </div>
  {/if}
{/snippet}

{#snippet licenseRow()}
  <div>
    <dt>License</dt>
    <dd>{lic.text} · <a class="linkish" href={lic.url} target="_blank" rel="noreferrer">{lic.label}</a></dd>
  </div>
{/snippet}

<article bind:this={article} class="st-store it-card" class:off={!on} class:flash={flashing} data-testid="store-card-itch">
  <header class="st-store-head">
    <StoreMark source="itch" size="lg" />
    <div class="st-store-id">
      <b>itch.io</b>
      <span class="g-note" data-testid="store-card-account-itch">{itchAccountLine(status)}</span>
    </div>
    <span class="pill {pill.tone}" data-testid="store-card-pill-itch">
      {#if pill.tone === 'ok'}<Icon name="check" size={12} />{:else if pill.tone === 'busy'}<span class="spin"></span>{/if}{pill.text}
    </span>
  </header>

  {#if confirming}
    {@const c = itchDisconnectConfirm(status)}
    <div class="confirm" data-testid="store-disconnect-confirm-itch">
      <p><b>{c.bold}</b> {c.rest}</p>
      <div class="g-actions">
        <button class="g-btn danger" data-testid="store-disconnect-go-itch" onclick={() => void disconnect()}>Disconnect</button>
        <button class="g-btn secondary" data-testid="store-disconnect-cancel-itch" onclick={() => (confirming = false)}>Cancel</button>
      </div>
    </div>
  {:else if !on}
    {#if !keyOpen && !waiting}<p class="g-note st-lede">{itchNotConnectedLede(status)}</p>{/if}
    {@render signInPart()}
    <dl class="g-kv">
      <div>
        <dt>Store tool</dt>
        <dd>
          <span class="tool" data-testid="store-card-tool-itch">
            {#if status.tool.state === 'installing'}Installing butler…{:else}{tool.text}{/if}
          </span>
        </dd>
      </div>
      {@render licenseRow()}
    </dl>
  {:else}
    {#if expired}
      {@const w = expiredWarning(status)}
      <p class="warnline" data-testid="store-expired-itch"><b>{w.bold}</b> {w.rest}</p>
      {@render signInPart()}
    {:else if keyOpen}
      {@render keyForm(true)}
    {/if}
    <dl class="g-kv">
      <div><dt>Account</dt><dd>{status.username}</dd></div>
      {#if via}
        <div>
          <dt>Signed in with</dt>
          <dd>
            <span data-testid="itch-signed-in-with">{via}</span>
            {#if canSwitch && !keyOpen}<button class="small-btn switch-key" data-testid="itch-switch-key" onclick={() => void openKey()}>{ITCH_USE_KEY_SHORT}</button>{/if}
          </dd>
        </div>
      {/if}
      <div>
        <dt>Games you own</dt>
        <dd data-testid="store-card-owned-itch">
          {#if owned === null}<span class="spin"></span>&nbsp;Loading…{:else}{owned}{/if}
        </dd>
      </div>
      {#if hidden}<div><dt>Not shown</dt><dd data-testid="itch-not-shown">{hidden}</dd></div>{/if}
      <div>
        <dt>Store tool</dt>
        <dd>
          <span class="tool" data-testid="store-card-tool-itch">
            {#if tool.kind === 'installing'}
              <span>{tool.text}</span><span class="bar"><b style:width={`${tool.pct}%`}></b></span>
            {:else if tool.kind === 'failed' || tool.kind === 'python'}
              <span class="errline">{tool.text}</span>
              {#if tool.kind === 'failed'}<button class="small-btn primary" onclick={() => installTool('itch')}>{tool.button}</button>{/if}
            {:else if tool.kind === 'missing'}
              <span>{tool.text}</span><button class="small-btn primary" onclick={() => installTool('itch')}>{tool.button}</button>
            {:else}
              <span>{tool.text}</span>
            {/if}
          </span>
        </dd>
      </div>
      {@render licenseRow()}
      <div>
        <dt>Install folder</dt>
        <dd class="folder"><code>{status.install_dir}</code><button class="small-btn" onclick={() => void changeFolder()}>Change…</button></dd>
      </div>
    </dl>
    <div class="g-actions">
      {#if !expired}
        <button class="g-btn" data-testid="store-show-itch" onclick={() => showInLibrary('itch')}>Show in Library</button>
      {/if}
      <button class="g-btn secondary" data-testid="store-refresh-itch" onclick={() => refreshStore('itch')}>Refresh games</button>
      <button class="g-btn secondary destructive" data-testid="store-disconnect-itch" onclick={() => (confirming = true)}>Disconnect…</button>
    </div>
  {/if}
</article>

<style>
  .st-lede {
    max-width: 640px;
  }

  .st-store {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    border-radius: var(--r-row);
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .st-store.off {
    border-style: dashed;
    border-color: var(--line-strong);
  }

  .st-store.flash {
    outline: 2px solid var(--primary);
    outline-offset: 2px;
    transition: outline-color 600ms;
  }

  .st-store-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .st-store-id {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin-right: auto;
    min-width: 0;
  }

  .st-store-id b {
    color: var(--text-h);
    font-size: 14px;
  }

  /* The prototype's `.pill-s` (Settings › Systems' status pill). */
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    font-weight: 600;
    padding: 2px 10px;
    border-radius: var(--r-pill);
    border: 1px solid var(--line);
    color: var(--text-muted);
    white-space: nowrap;
  }

  .pill.ok {
    color: var(--text-h);
  }

  .pill.ok :global(svg) {
    color: var(--primary);
  }

  .pill.warn {
    background: var(--warning);
    border-color: var(--warning);
    color: #1a1a12;
  }

  .pill .spin {
    margin-right: 4px;
  }

  .st-store :global(.g-kv > div) {
    grid-template-columns: 150px minmax(0, 1fr);
    padding: 6px 0;
  }

  .st-store dd {
    flex-wrap: wrap;
    gap: 6px 8px;
  }

  .st-store code {
    font: 12px ui-monospace, monospace;
  }

  .tool {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .bar {
    display: block;
    width: 140px;
    height: 6px;
    border-radius: var(--r-pill);
    background: var(--field);
    overflow: hidden;
  }

  .bar b {
    display: block;
    height: 100%;
    background: var(--primary);
  }

  .bar.wide {
    width: 100%;
    height: 4px;
    background: var(--line);
  }

  .errline {
    margin: 0;
    color: var(--danger);
    font-size: 13px;
  }

  .warnline {
    margin: 0;
    padding: 8px 12px;
    border-radius: var(--r-row);
    border-left: 3px solid var(--warning);
    background: color-mix(in srgb, var(--warning) 10%, transparent);
    font-size: 13px;
    color: var(--text);
  }

  /* Prototype `itch.css` `.it-wait` on `.st-managed`'s grey box. */
  .it-wait {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border-radius: var(--r-control);
    background: var(--field);
    font-size: 13px;
    color: var(--text-muted);
  }

  .it-wait-h {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-h);
    font-size: 14px;
  }

  .it-wait .it-tool {
    font-size: 12px;
  }

  .field {
    font: inherit;
    font-size: 13px;
    padding: 7px 10px;
    border-radius: var(--r-control);
    border: 1px solid var(--line);
    background: var(--field);
    color: var(--text-h);
    min-width: 0;
  }

  .field:disabled {
    color: var(--text-muted);
  }

  .sub {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .sub h4 {
    margin: 0;
    font-size: 13px;
    color: var(--text-h);
  }

  /* Prototype `.st-keyrow`. */
  .keyrow {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }

  .keyrow .field {
    flex: 1 1 260px;
    max-width: 420px;
  }

  .help {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .asking {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .confirm {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border-radius: var(--r-row);
    border: 1px solid var(--danger);
    background: color-mix(in srgb, var(--danger) 6%, transparent);
  }

  .confirm p {
    margin: 0;
    font-size: 13px;
    color: var(--text);
  }

  .confirm b {
    color: var(--text-h);
  }

  .g-btn.danger {
    background: var(--danger);
    border-color: var(--danger);
    color: var(--on-danger);
  }

  .g-btn.secondary.destructive {
    color: var(--danger);
  }

  .small-btn {
    font: inherit;
    font-size: 12px;
    padding: 5px 10px;
    border-radius: var(--r-chip);
    border: 1px solid var(--border);
    background: transparent;
    color: var(--text-h);
    cursor: pointer;
  }

  /* ItchStore prototype `.it-card .kv dd .small-btn`. */
  .small-btn.switch-key {
    margin-left: 8px;
  }

  .small-btn.primary {
    background: var(--primary);
    border-color: var(--primary);
    color: var(--on-primary);
  }

  .linkish {
    color: var(--primary);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .spin {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 2px solid var(--line-strong);
    border-top-color: var(--primary);
    animation: spin 800ms linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
    }
  }
</style>
