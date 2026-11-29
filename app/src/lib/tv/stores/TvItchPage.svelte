<script lang="ts">
  // Settings › Game stores › itch.io (TVItchStore README; prototype
  // `titPage`). Not connected: the lede, any sign-in error as a warning
  // note, Use an API key instead (the on-screen keyboard), Store tool and
  // License, with Sign in with itch.io (Start; Try again after a failure
  // other than port busy) and "Opens itch.io in the web browser" beside it.
  // Connected: Account, Signed in with, Games you own, Not shown, Store tool
  // (or Install / Try again), License, Install folder, Show in Library,
  // Refresh games and Disconnect…. Login expired: the warning, the sign-in
  // rows, then the connected rows.
  import { api } from '../../api';
  import { itchSignInError } from '../../gamestores/itch';
  import { gameStores } from '../../stores/gameStores.svelte';
  import { openFolderBrowser } from '../gameActions';
  import { popPage } from '../nav.svelte';
  import { confirmBox } from '../overlays/overlays.svelte';
  import type { PageRow } from '../pages/pageRows';
  import { useScreen } from '../screen.svelte';
  import TvButton from '../ui/TvButton.svelte';
  import TvPageRows from '../ui/TvPageRows.svelte';
  import TvStoreMark from './TvStoreMark.svelte';
  import { card, fail, installTool, refreshStore, showStoreInLibrary } from './storeActions';
  import { disconnectedCard, ownedValue } from './storeWords';
  import { itchDisconnectBox, itchMainLabel, itchPageRows, itchPageSub, ITCH_MAIN_SUMMARY, type ItchAct } from './itchWords';
  import { openItchKeyPage, startItchSignIn } from './itchTv.svelte';

  let status = $derived(gameStores.status('itch'));
  let errorMessage = $derived(gameStores.loginError('itch'));
  let error = $derived(errorMessage.trim() === '' ? null : itchSignInError(errorMessage, status?.tool.state === 'failed', gameStores.loginCode('itch')));
  let nowSeconds = $derived.by(() => {
    void status;
    return Math.floor(Date.now() / 1000);
  });

  function run(act: ItchAct): void {
    const st = status;
    if (!st) return;
    switch (act) {
      case 'key':
        void openItchKeyPage();
        return;
      case 'tool':
        installTool('itch');
        return;
      case 'folder':
        openFolderBrowser({
          title: 'Folder for new itch.io games',
          start: st.install_dir.replace(/[\\/][^\\/]*$/, ''),
          onPick: (p) => void api.storeSetInstallDir('itch', p).then(() => card(`New itch.io games install in ${p}`), fail),
        });
        return;
      case 'library':
        showStoreInLibrary('itch');
        return;
      case 'refresh':
        refreshStore('itch');
        return;
      case 'disconnect':
        void confirmBox({
          ...itchDisconnectBox(st),
          danger: true,
          onOk: () =>
            void api.storeDisconnect('itch').then(() => {
              const c = disconnectedCard('itch');
              card(c.text, 'success', c.sub);
              void popPage();
            }, fail),
        });
    }
  }

  let rows = $derived.by((): PageRow[] => {
    const st = status;
    if (!st) return [];
    return itchPageRows(st, { error, errorMessage, owned: ownedValue(st, nowSeconds) }).map((r): PageRow => {
      if (r.kind !== 'row') return r;
      const { act, busy, ...rest } = r;
      return { ...rest, valueWarn: r.warn, disabled: busy, why: busy ? 'Installing butler…' : undefined, run: () => run(act) };
    });
  });

  let mainLabel = $derived(status ? itchMainLabel(status, error) : null);
  let sub = $derived(status ? itchPageSub(status) : null);

  useScreen({
    hints: () => (mainLabel ? [{ button: 'MENU', label: 'Sign in' }] : []),
    main: () => (mainLabel ? { disabled: false, press: () => void startItchSignIn() } : null),
  });
</script>

<div class="page" data-scroll="page" data-testid="tv-itch-page">
  <div class="page-in" data-nav="v" id="rows-page">
    <h1 data-testid="tv-rows-title"><TvStoreMark source="itch" lg /> itch.io</h1>
    {#if sub}
      <p class="sub" data-testid="tv-rows-sub">{sub.text}{#if sub.bold}<b>{sub.bold}</b>{/if}</p>
    {/if}
    <TvPageRows {rows} />
    {#if mainLabel}
      <div class="bk-foot">
        <span class="muted" data-testid="tv-rows-summary">{ITCH_MAIN_SUMMARY}</span>
        <TvButton k="main" primary glyph="MENU" testId="tv-rows-main" onA={() => void startItchSignIn()}>{mainLabel}</TvButton>
      </div>
    {/if}
  </div>
</div>
