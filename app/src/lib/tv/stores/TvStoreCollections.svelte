<script lang="ts">
  // Library › Steam / GOG › Collections and one collection in TV mode
  // (TVStores README § Collections: Steam and GOG; prototype `tscPaint`).
  // The overview: "Steam · Collections", its count and Refresh, then one
  // tile per collection (cover strip, name with Favorites' star, "3 games ·
  // 2 installed · 2 not shown", a dynamic one's Dynamic line; A opens it,
  // with the list under Collections open and focus in its grid), Hidden
  // games' tile last after a hairline, GOG's Galaxy line; or a panel in
  // their place (reading / loading, No collections yet with Refresh only,
  // Steam isn't installed, Sign in to Steam on this PC, couldn't read /
  // load). A collection: "Cozy evenings · Steam collection", its count
  // ("1 of 3 games match" while searching), the description line, the
  // Dynamic and "2 not shown" chips, Open Steam / Open GOG.com on Hidden
  // games, Refresh and Y Search, then the store's own covers (A Details, X
  // Play / Install… / Install in Steam) or a panel (empty, dynamic with no
  // matches, only items GRID doesn't list, no hidden games, no match). Y is
  // the Library tab's (TvLibrary).
  import { steamRecheck } from './storeActions';
  import {
    colChips,
    colCount,
    colDescription,
    colMatchCount,
    colNoMatch,
    colPanel,
    colsLoadingLine,
    colsNoneHidLine,
    colsOverviewCount,
    colsOverviewPanel,
    colsOverviewRefresh,
    colsOverviewTitle,
    colsTiles,
    colTitle,
    findStoreCollection,
    GOG_GALAXY_LINE,
    storeColsOverview,
    storeColView,
    type StoreColAct,
    type StoreColPanel,
    type StoreColTile,
    type StoreColView,
  } from '../../gamestores/storeCollections';
  import { liveJobFor } from '../../gamestores/jobs';
  import { downloads } from '../../stores/downloads.svelte';
  import { gameStores } from '../../stores/gameStores.svelte';
  import { refreshStoreCollections, storeCols } from '../../stores/storeCollections.svelte';
  import { tvf } from '../focus/actions';
  import Glyph from '../glyphs/Glyph.svelte';
  import TvButton from '../ui/TvButton.svelte';
  import TvChip from '../ui/TvChip.svelte';
  import TvGrid from '../ui/TvGrid.svelte';
  import TvIcon from '../ui/TvIcon.svelte';
  import TvStoreArt from './TvStoreArt.svelte';
  import TvStoreCover from './TvStoreCover.svelte';
  import TvStoreMark from './TvStoreMark.svelte';
  import { openStoreGame, quickStore } from './storeActions';
  import { openStoreColTv, openStoreLibraryTv } from './storeColsTv';
  import { tvQuick } from './storeWords';

  let { view, query }: { view: StoreColView; query: string } = $props();

  let source = $derived(view.source);
  let st = $derived(storeCols.state(source));
  let status = $derived(gameStores.status(source));
  let nowSeconds = $derived.by(() => {
    void st.refreshedAt;
    void status?.refreshed_at;
    return Math.floor(Date.now() / 1000);
  });
  const gameOf = (key: string) => gameStores.game(key);

  let overview = $derived(storeColsOverview(source, status, st));
  let collection = $derived(view.kind === 'one' ? findStoreCollection(st, view.id) : null);
  let grid = $derived(collection ? storeColView(collection, gameOf, query) : null);
  let panel = $derived<StoreColPanel | null>(
    view.kind === 'all' ? colsOverviewPanel(source, overview, status, 'tv') : grid ? colPanel(source, grid, 'tv') : null,
  );
  let tiles = $derived(view.kind === 'all' && (overview === 'ok' || overview === 'nonehid') ? colsTiles(source, st, gameOf, '') : { tiles: [], hidden: null });
  let head = $derived(collection ? colTitle(source, collection) : null);
  let chips = $derived(grid ? colChips(source, grid) : null);
  let desc = $derived(collection ? colDescription(source, collection) : '');
  let searchingNow = $derived(query.trim() !== '');

  function act(a: StoreColAct) {
    switch (a) {
      case 'refresh':
      case 'retry':
        void refreshStoreCollections(source, { quiet: collection !== null });
        return;
      case 'recheck':
        void steamRecheck().then(() => refreshStoreCollections('steam'));
        return;
      case 'open_store':
        openStoreLibraryTv(source);
        return;
    }
  }

  const coverKey = (key: string) => `tsc${key}`;
</script>

{#snippet tileOf(t: StoreColTile)}
  <button class="tit-tile" class:hid={t.hidden} data-k={`tsc-${t.key}`} data-al="Open" data-testid={`tv-${t.testId}`} use:tvf={{ a: () => void openStoreColTv(t.key) }}>
    <span class="tit-strip" class:none={t.covers.length === 0}>
      {#if t.covers.length === 0}
        <TvStoreMark {source} lg />
      {:else}
        {#each t.covers as c, i (i)}<span><TvStoreArt url={c} alt="" placeholder="" /></span>{/each}
      {/if}
    </span>
    <b
      >{t.name}{#if t.star}<span class="trc-mark star"><TvIcon name="star" px={16} /></span>{/if}{#if t.hidden}<span class="trc-mark"
          ><TvIcon name="eyeOff" px={16} /></span
        >{/if}</b
    >
    <span class="muted">{#if t.dynamic}<span class="trc-smart"><TvIcon name="funnel" px={15} />Dynamic</span><span>·</span>{/if}<span>{t.line}</span></span>
    {#if t.sub}<span class="muted trc-tsub">{t.sub}</span>{/if}
  </button>
{/snippet}

{#snippet statePanel(p: StoreColPanel)}
  <TvGrid id="lib-grid" scroll="lib-grid" testId={`tv-${source}-cols-panel`}>
    <div class="sstate" class:err={p.tone === 'err'} data-testid={`tv-${p.testId}`}>
      <TvStoreMark {source} lg />
      <h2>{p.title}</h2>
      <p>{p.body}</p>
      {#if p.actions.length}
        <div class="btns" data-nav="h">
          {#each p.actions as a (a.act)}
            <TvButton k={`tscb-${a.act}`} primary={a.primary} testId={`tv-store-cols-panel-${a.act}`} onA={() => act(a.act)}>{a.label}</TvButton>
          {/each}
        </div>
      {/if}
    </div>
  </TvGrid>
{/snippet}

<div class="vh two" id="lib-h" data-testid="tv-store-cols-header">
  {#if collection && head && grid && chips}
    <div class="vh-top">
      <h1 data-testid="tv-lib-name">
        {head.title}{#if head.star}<span class="trc-mark star"><TvIcon name="star" px={20} /></span>{/if}
        <span class="muted">· {head.sub}</span>
      </h1>
      <span class="cnt" data-testid="tv-lib-count">{searchingNow && grid.all.length > 0 ? colMatchCount(grid) : colCount(source, grid, status?.refreshed_at ?? 0, nowSeconds)}</span>
    </div>
    {#if desc}<p class="trc-desc" data-testid="tv-store-collection-desc">{desc}</p>{/if}
    <div class="vh-row" data-nav="h">
      {#if chips.dynamic}<TvChip testId="tv-store-collection-dynamic"><TvIcon name="funnel" px={15} />Dynamic</TvChip>{/if}
      {#if chips.notShown}<TvChip testId="tv-store-collection-not-shown">{chips.notShown}</TvChip>{/if}
      {#if searchingNow}<TvChip testId="tv-lib-search">Search: <b>{query}</b></TvChip>{/if}
      <span class="sp"></span>
      {#if chips.open}<TvButton k="tsch-open" al="Open" testId="tv-store-collection-open-store" onA={() => act('open_store')}>{chips.open}</TvButton>{/if}
      <TvButton k="tsch-ref" al="Refresh" testId="tv-store-cols-refresh" onA={() => act('refresh')}>Refresh</TvButton>
      {#if grid.all.length > 0}<TvChip glyph="Y">Search</TvChip>{/if}
    </div>
  {:else}
    {@const t = colsOverviewTitle(source)}
    <div class="vh-top">
      <h1 data-testid="tv-lib-name"><TvStoreMark {source} />{t.title} <span class="muted">· {t.sub}</span></h1>
      <span class="cnt" data-testid="tv-lib-count">{colsOverviewCount(source, overview, st, status?.refreshed_at ?? 0, nowSeconds)}</span>
    </div>
    <div class="vh-row" data-nav="h">
      <span class="sp"></span>
      {#if view.kind === 'all' && colsOverviewRefresh(overview)}
        <TvButton k="tsch-ref" al="Refresh" testId="tv-store-cols-refresh" onA={() => act('refresh')}>Refresh</TvButton>
      {/if}
    </div>
  {/if}
</div>

{#if view.kind === 'all'}
  {#if overview === 'loading'}
    <TvGrid id="lib-grid" scroll="lib-grid" testId={`tv-${source}-cols-loading`}>
      <div class="sload" style="grid-column:1/-1">
        <p class="note"><span class="sspin"></span> {colsLoadingLine(source)}</p>
        <div class="tit-tiles" aria-hidden="true"><i class="tit-tile sk"></i><i class="tit-tile sk"></i><i class="tit-tile sk"></i></div>
      </div>
    </TvGrid>
  {:else if panel}
    {@render statePanel(panel)}
  {:else}
    <TvGrid id="lib-grid" scroll="lib-grid" testId={`tv-${source}-cols-tiles`}>
      {#if overview === 'nonehid'}
        <p class="trc-noown" data-testid={`tv-${source}-collections-nonehid`}>{colsNoneHidLine(source, 'tv')}</p>
      {:else}
        <div class="tit-tiles">
          {#each tiles.tiles as t (t.key)}{@render tileOf(t)}{/each}
        </div>
      {/if}
      {#if tiles.hidden}
        <div class="tit-tiles tsc-hidrow" class:alone={overview === 'nonehid'}>{@render tileOf(tiles.hidden)}</div>
      {/if}
      {#if source === 'gog'}<p class="tsc-foot" data-testid="tv-gog-collections-galaxy">{GOG_GALAXY_LINE}</p>{/if}
    </TvGrid>
  {/if}
{:else if grid}
  {#if panel}
    {@render statePanel(panel)}
  {:else}
    <TvGrid id="lib-grid" scroll="lib-grid" items={grid.shown} key={(g) => coverKey(g.key)} cover={(g) => g.cover} listKey={`store-col:${source}:${collection?.id}`} testId="tv-lib-grid">
      {#snippet cell(g)}
        {@const j = liveJobFor(downloads.entries, g.key)}
        {@const q = tvQuick(g, status, j)}
        <TvStoreCover
          k={coverKey(g.key)}
          game={g}
          job={j}
          quick={q}
          testId={`tv-store-col-cover-${g.store_id}`}
          onA={() => openStoreGame(g.key, g.title)}
          onX={() => quickStore(g, q)}
        />
      {/snippet}
      {#if grid.state === 'nomatch'}
        <div class="empty" data-testid="tv-lib-empty">
          <h2>{colNoMatch(grid.collection, query)}</h2>
          Press <Glyph button="Y" /> to change the search.
        </div>
      {/if}
    </TvGrid>
  {/if}
{/if}
