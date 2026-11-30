<script lang="ts">
  // Library › RomM › Platforms and Library › RomM › Collections in TV mode
  // (TVRommStorefront README § Library › RomM › Platforms and Collections;
  // prototype `trcPaint`). Platforms: "RomM · Platforms", "9 platforms · 26
  // games on RomM", a Settings › Systems header button, then one tile per
  // platform (cover strip, name, "3 games on RomM · 1 installed", "No
  // default emulator"). Collections: "RomM · Collections", "6 yours · 3
  // public · updated 2 min ago", Refresh, the Yours heading and its tiles,
  // the Public heading ("3 · shared by other people on <host>") and its
  // tiles, or a panel in their place (loading, no collections, can't load
  // with Retry; only public: "None of your own yet…" in place of Yours).
  // A on a tile opens its platform or collection, opens the list under its
  // row, and puts focus in its grid. No Y, LT or RT here.
  import { tick } from 'svelte';
  import {
    COLS_LOADING,
    COLS_TITLE,
    colsOverview,
    colsOverviewCount,
    colsOverviewPanel,
    colsOverviewRefresh,
    colTile,
    NO_EMULATOR_LINE,
    NONE_OF_YOUR_OWN,
    parseRommColKey,
    PLATFORMS_TITLE,
    publicNote,
    ROMM_COLS_FOLD,
    ROMM_PLATFORMS_FOLD,
    SYSTEMS_BUTTON,
    type RommColAct,
    type RommColTile,
  } from '../../../../romm/collections';
  import { platformsOverviewCount, platformTiles } from '../../../../romm/platformsOverview';
  import type { RommRailKey, RommRailRow } from '../../../../romm/rail';
  import RommStripCell from '../../../../romm/RommStripCell.svelte';
  import { installed } from '../../../../stores/installed.svelte';
  import { navigation } from '../../../../stores/navigation.svelte';
  import { ensurePlatformCovers, ensureRommCollection, loadRommCollections, rommCols, whenRommCollection } from '../../../../stores/rommCollections.svelte';
  import { setRailGroupClosed } from '../../../../stores/uiSettings.svelte';
  import type { Catalog } from '../../../../server/catalog.svelte';
  import { tvf } from '../../../focus/actions';
  import { focused, railOpen, scope, setFocus } from '../../../nav.svelte';
  import TvRommMark from '../../../romm/TvRommMark.svelte';
  import { rommRowKey, selectRommView } from '../../../romm/tvRomm.svelte';
  import TvButton from '../../../ui/TvButton.svelte';
  import TvGrid from '../../../ui/TvGrid.svelte';
  import TvIcon from '../../../ui/TvIcon.svelte';

  let {
    mode,
    catalog,
    platformRows,
    host,
  }: {
    mode: 'platforms' | 'collections';
    catalog: Catalog;
    /** The Platforms row's nested platform rows. */
    platformRows: readonly RommRailRow[];
    host: string;
  } = $props();

  let st = $derived(rommCols.state);
  let nowSeconds = $derived.by(() => {
    void st.refreshedAt;
    return Math.floor(Date.now() / 1000);
  });

  $effect(() => {
    if (mode === 'platforms') ensurePlatformCovers(platformRows.flatMap((r) => (r.platform ? [r.platform.id] : [])));
  });
  let pTiles = $derived(mode === 'platforms' ? platformTiles(platformRows, installed.list, catalog.platforms, (id) => rommCols.covers(id), catalog.defaultEmulators) : []);

  let view = $derived(colsOverview(st));
  let panel = $derived(colsOverviewPanel(st, 'tv', host));
  let own = $derived(st.own.map((c) => colTile(st, c, catalog.platforms)));
  let pub = $derived(st.public.map((c) => colTile(st, c, catalog.platforms)));

  function act(a: RommColAct) {
    if (a === 'refresh' || a === 'retry') void loadRommCollections();
  }

  /** A on a tile: the list under its row opens and focus goes into that view's grid. */
  async function openTile(key: string) {
    setRailGroupClosed(mode === 'platforms' ? ROMM_PLATFORMS_FOLD : ROMM_COLS_FOLD, false);
    selectRommView(key as RommRailKey);
    // A platform's or a collection's games load as it opens (started here, so
    // the view's own load finds it under way): focus goes into its grid once
    // they're here.
    const col = parseRommColKey(key);
    const platformId = platformRows.find((r) => r.key === key)?.platform?.id ?? null;
    let loading: Promise<unknown> | null = null;
    if (col?.kind === 'one') {
      ensureRommCollection(col.id);
      loading = whenRommCollection(col.id);
    } else if (platformId !== null && catalog.activePlatform !== platformId) {
      loading = catalog.selectPlatform(platformId);
    }
    await tick();
    const rowKey = rommRowKey(key as RommRailKey);
    const row = scope()?.querySelector<HTMLElement>(`[data-k="${rowKey}"]`) ?? null;
    if (row) setFocus(row, { instant: true });
    if (loading !== null) {
      await loading;
      await tick();
      // The player moved on meanwhile: leave the focus where it is.
      if (focused()?.getAttribute('data-k') !== rowKey) return;
    }
    railOpen();
  }
</script>

{#snippet strip(covers: readonly string[], one: boolean)}
  <span class="tit-strip" class:one class:none={covers.length === 0}>
    {#if covers.length === 0}
      <TvRommMark lg />
    {:else}
      {#each covers as c, i (i)}<RommStripCell cover={c} />{/each}
    {/if}
  </span>
{/snippet}

{#snippet colTileOf(t: RommColTile)}
  <button class="tit-tile" data-k={`tc-${t.id}`} data-al="Open" data-testid={`tv-${t.testId}`} use:tvf={{ a: () => void openTile(t.key) }}>
    {@render strip(t.covers, t.one)}
    <b>{t.name}{#if t.star}<span class="trc-mark star"><TvIcon name="star" px={16} /></span>{/if}</b>
    <span class="muted">{#if t.smart}<span class="trc-smart"><TvIcon name="funnel" px={15} />Smart</span><span>·</span>{/if}<span>{t.line}</span></span>
    {#if t.sub}<span class="muted trc-tsub">{t.sub}</span>{/if}
  </button>
{/snippet}

<div class="vh two" id="lib-h" data-testid={mode === 'platforms' ? 'tv-romm-platforms-header' : 'tv-romm-cols-header'}>
  {#if mode === 'platforms'}
    <div class="vh-top">
      <h1 data-testid="tv-lib-name"><TvRommMark />{PLATFORMS_TITLE.title} <span class="muted">· {PLATFORMS_TITLE.sub}</span></h1>
      <span class="cnt" data-testid="tv-lib-count">{platformsOverviewCount(platformRows)}</span>
    </div>
    <div class="vh-row" data-nav="h">
      <span class="sp"></span>
      <TvButton k="tp-sys" al="Open" testId="tv-romm-platforms-systems" onA={() => navigation.goSettings('systems')}>{SYSTEMS_BUTTON}</TvButton>
    </div>
  {:else}
    <div class="vh-top">
      <h1 data-testid="tv-lib-name"><TvRommMark />{COLS_TITLE.title} <span class="muted">· {COLS_TITLE.sub}</span></h1>
      <span class="cnt" data-testid="tv-lib-count">{colsOverviewCount(st, nowSeconds, host)}</span>
    </div>
    <div class="vh-row" data-nav="h">
      <span class="sp"></span>
      {#if colsOverviewRefresh(st)}<TvButton k="tch-ref" al="Refresh" testId="tv-romm-cols-refresh" onA={() => act('refresh')}>Refresh</TvButton>{/if}
    </div>
  {/if}
</div>

{#if mode === 'platforms'}
  <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-romm-platform-tiles">
    <div class="tit-tiles">
      {#each pTiles as t (t.key)}
        <button class="tit-tile" data-k={`tp-${t.key}`} data-al="Open" data-testid={`tv-${t.testId}`} use:tvf={{ a: () => void openTile(t.key) }}>
          {@render strip(t.covers, false)}
          <b>{t.label}</b>
          <span class="muted">{t.line}</span>
          {#if t.noEmulator}<span class="trc-warn">{NO_EMULATOR_LINE}</span>{/if}
        </button>
      {/each}
    </div>
  </TvGrid>
{:else if view === 'loading'}
  <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-romm-cols-loading">
    <div class="sload" style="grid-column:1/-1">
      <p class="note"><span class="sspin"></span> {COLS_LOADING}</p>
      <div class="tit-tiles" aria-hidden="true"><i class="tit-tile sk"></i><i class="tit-tile sk"></i><i class="tit-tile sk"></i></div>
    </div>
  </TvGrid>
{:else if panel}
  <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-romm-cols-panel">
    <div class="sstate" class:err={panel.tone === 'err'} data-testid={`tv-${panel.testId}`}>
      <TvRommMark lg />
      <h2>{panel.title}</h2>
      <p>{panel.body}</p>
      <div class="btns" data-nav="h">
        {#each panel.actions as a (a.act)}
          <TvButton k={`tcb-${a.act}`} primary={a.primary} testId={`tv-romm-cols-${a.act}`} onA={() => act(a.act)}>{a.label}</TvButton>
        {/each}
      </div>
    </div>
  </TvGrid>
{:else}
  <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-romm-cols-tiles">
    {#if own.length > 0}
      <h2 class="trc-gh">Yours <span class="muted">{own.length}</span></h2>
      <div class="tit-tiles">
        {#each own as t (t.key)}{@render colTileOf(t)}{/each}
      </div>
    {:else}
      <p class="trc-noown" data-testid="tv-romm-cols-none-own">{NONE_OF_YOUR_OWN}</p>
    {/if}
    {#if pub.length > 0}
      <h2 class="trc-gh">Public <span class="muted">{pub.length} · {publicNote(host, 'tv')}</span></h2>
      <div class="tit-tiles">
        {#each pub as t (t.key)}{@render colTileOf(t)}{/each}
      </div>
    {/if}
  </TvGrid>
{/if}
