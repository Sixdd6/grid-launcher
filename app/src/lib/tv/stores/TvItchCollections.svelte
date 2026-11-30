<script lang="ts">
  // Library › itch.io › Collections and one collection in TV mode
  // (TVItchStore README § Collections; prototype `titColPaint`). The
  // overview: "itch.io · Collections", its count and Refresh, then one tile
  // per collection (cover strip, title, "4 games · 2 you don't own · 3 not
  // shown"; A opens it, with the list under Collections open and focus in
  // its grid), or a panel in their place (loading, no collections, the
  // browser sign-in's note with Use an API key, can't load with Retry). A
  // collection: "Cozy picks · itch.io collection", its count, the "3 not
  // shown" chip, Refresh, "LT Games you don't own: Hidden / Shown" and
  // "Y Search", then its covers (installed and owned as in the itch.io
  // library, FREE with X Install…, NOT OWNED desaturated with A Buy on
  // itch.io and no game page) or a panel (loading, only games you don't own,
  // empty, only non-games, can't load, no search match). LT and Y are the
  // Library tab's (TvLibrary).
  import { tick } from 'svelte';
  import { api, type ItchCollectionGame, type StoreGame } from '../../api';
  import {
    colGameMatches,
    colTag,
    ITCH_COL_SUB,
    ITCH_COLS_FOLD,
    ITCH_COLS_LOADING,
    ITCH_COLS_TITLE,
    ITCH_UNOWNED_TV,
    itchBuyCard,
    itchColCount,
    itchColHiddenChip,
    itchColLoading,
    itchColNoMatch,
    itchColPanel,
    itchColRefresh,
    itchColView,
    itchOverview,
    itchOverviewCount,
    itchOverviewPanel,
    itchOverviewRefresh,
    itchTiles,
    type ItchColAct,
    type ItchColPanel,
    type ItchColView,
  } from '../../gamestores/itchCollections';
  import { liveJobFor } from '../../gamestores/jobs';
  import { downloads } from '../../stores/downloads.svelte';
  import { gameStores } from '../../stores/gameStores.svelte';
  import { itchCols, refreshItchCollection, refreshItchCollections } from '../../stores/itchCollections.svelte';
  import { setItchShowUnowned, setRailGroupClosed, uiSettings } from '../../stores/uiSettings.svelte';
  import { tvf } from '../focus/actions';
  import Glyph from '../glyphs/Glyph.svelte';
  import { railOpen, scope, setFocus } from '../nav.svelte';
  import TvButton from '../ui/TvButton.svelte';
  import TvChip from '../ui/TvChip.svelte';
  import TvGrid from '../ui/TvGrid.svelte';
  import { selectLibCols } from '../tabs/library/library.svelte';
  import TvStoreArt from './TvStoreArt.svelte';
  import TvStoreCover from './TvStoreCover.svelte';
  import TvStoreMark from './TvStoreMark.svelte';
  import { card, fail, openStoreGame, quickStore } from './storeActions';
  import { tvQuick } from './storeWords';
  import { openItchKeyPage } from './itchTv.svelte';

  let { view, query }: { view: ItchColView; query: string } = $props();

  let st = $derived(itchCols.state);
  let status = $derived(gameStores.status('itch'));
  let showUnowned = $derived(uiSettings.itchShowUnowned);
  let nowSeconds = $derived.by(() => {
    void st.refreshedAt;
    return Math.floor(Date.now() / 1000);
  });

  let collection = $derived(view.kind === 'one' ? (st.collections.find((c) => c.id === view.id) ?? null) : null);
  let games = $derived(collection ? itchCols.games(collection.id) : undefined);
  let grid = $derived(collection ? itchColView(collection, games, showUnowned, (g) => colGameMatches(g, query)) : null);
  let panel = $derived<ItchColPanel | null>(collection ? (grid ? itchColPanel(grid, games, 'tv') : null) : itchOverviewPanel(st, 'tv'));
  let overview = $derived(itchOverview(st));
  let tiles = $derived(view.kind === 'all' && overview === 'ok' ? itchTiles(st, showUnowned) : []);
  let chip = $derived(grid ? itchColHiddenChip(grid) : null);
  let refresh = $derived(collection ? grid !== null && itchColRefresh(grid) : itchOverviewRefresh(st));

  function act(a: ItchColAct) {
    switch (a) {
      case 'refresh':
      case 'retry':
        if (collection) void refreshItchCollection(collection.id);
        else void refreshItchCollections();
        return;
      case 'use_key':
        void openItchKeyPage();
        return;
      case 'show_unowned':
        setItchShowUnowned(true);
        card(ITCH_UNOWNED_TV.card(true));
        return;
      case 'open_itch':
      case 'open_keys':
        return;
    }
  }

  /** A on a tile: the list under Collections opens and focus goes into that collection's grid. */
  async function openTile(key: string) {
    setRailGroupClosed(ITCH_COLS_FOLD, false);
    selectLibCols(key);
    await tick();
    const row = scope()?.querySelector<HTMLElement>(`[data-k="r-${key}"]`) ?? null;
    if (row) setFocus(row, { instant: true });
    railOpen();
  }

  /** A on a game you don't own: its itch.io page opens in the browser over TV mode (designer decision 8). */
  function buy(e: ItchCollectionGame) {
    const c = itchBuyCard(e.game.title, 'tv');
    card(c.text, 'success', c.sub);
    api.itchOpenPage(e.store_url).catch(fail);
  }

  const shown = (e: ItchCollectionGame): StoreGame => gameStores.game(e.game.key) ?? e.game;
  const coverKey = (e: ItchCollectionGame) => `ic${e.game.key}`;
  const parts = (body: string, glyph: string) => body.split(glyph);
</script>

{#snippet statePanel(p: ItchColPanel)}
  <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-itch-cols-panel">
    <div class="sstate" class:err={p.tone === 'err'} data-testid={p.testId}>
      <TvStoreMark source="itch" lg />
      <h2>{p.title}</h2>
      <p>{#each parts(p.body, '(LT)') as part, i (i)}{#if i > 0}<Glyph button="LT" />{/if}{part}{/each}</p>
      {#if p.actions.length}
        <div class="btns" data-nav="h">
          {#each p.actions as a (a.act)}
            <TvButton k={`tcb-${a.act}`} primary={a.primary} testId={`tv-itch-cols-${a.act}`} onA={() => act(a.act)}>{a.label}</TvButton>
          {/each}
        </div>
      {/if}
    </div>
  </TvGrid>
{/snippet}

<div class="vh two" id="lib-h" data-testid="tv-itch-cols-header">
  {#if collection}
    <div class="vh-top">
      <h1 data-testid="tv-lib-name">{collection.title} <span class="muted">· {ITCH_COL_SUB}</span></h1>
      <span class="cnt" data-testid="tv-lib-count">{grid ? itchColCount(grid, showUnowned, st.refreshedAt, nowSeconds) : ''}</span>
    </div>
    <div class="vh-row" data-nav="h">
      {#if chip}<TvChip testId="tv-itch-col-hidden">{chip.text}</TvChip>{/if}
      {#if query.trim() !== ''}<TvChip testId="tv-lib-search">Search: <b>{query}</b></TvChip>{/if}
      <span class="sp"></span>
      {#if refresh}<TvButton k="tch-ref" al="Refresh" testId="tv-itch-cols-refresh" onA={() => act('refresh')}>Refresh</TvButton>{/if}
      <TvChip glyph="LT" testId="tv-itch-col-unowned">{ITCH_UNOWNED_TV.chip}<b>{ITCH_UNOWNED_TV.value(showUnowned)}</b></TvChip>
      <TvChip glyph="Y">Search</TvChip>
    </div>
  {:else}
    <div class="vh-top">
      <h1 data-testid="tv-lib-name">{ITCH_COLS_TITLE.title} <span class="muted">· {ITCH_COLS_TITLE.sub}</span></h1>
      <span class="cnt" data-testid="tv-lib-count">{itchOverviewCount(st, nowSeconds)}</span>
    </div>
    <div class="vh-row" data-nav="h">
      <span class="sp"></span>
      {#if refresh}<TvButton k="tch-ref" al="Refresh" testId="tv-itch-cols-refresh" onA={() => act('refresh')}>Refresh</TvButton>{/if}
    </div>
  {/if}
</div>

{#if view.kind === 'all'}
  {#if overview === 'loading'}
    <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-itch-cols-loading">
      <div class="sload" style="grid-column:1/-1">
        <p class="note"><span class="sspin"></span> {ITCH_COLS_LOADING}</p>
        <div class="tit-tiles" aria-hidden="true"><i class="tit-tile sk"></i><i class="tit-tile sk"></i><i class="tit-tile sk"></i></div>
      </div>
    </TvGrid>
  {:else if panel}
    {@render statePanel(panel)}
  {:else}
    <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-itch-cols-tiles">
      <div class="tit-tiles">
        {#each tiles as t (t.id)}
          <button class="tit-tile" data-k={`tc-${t.id}`} data-al="Open" data-testid={`tv-${t.testId}`} use:tvf={{ a: () => void openTile(t.key) }}>
            <span class="tit-strip" class:none={t.covers.length === 0}>
              {#if t.covers.length === 0}
                <TvStoreMark source="itch" lg />
              {:else}
                {#each t.covers as c, i (i)}<span><TvStoreArt url={c} alt="" placeholder="" /></span>{/each}
              {/if}
            </span>
            <b>{t.title}</b>
            <span class="muted">{t.line}</span>
          </button>
        {/each}
      </div>
    </TvGrid>
  {/if}
{:else if grid}
  {#if grid.state === 'loading'}
    <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-itch-col-loading">
      <div class="sload" style="grid-column:1/-1">
        <p class="note"><span class="sspin"></span> {itchColLoading(grid.title)}</p>
        <div class="sskel"><i></i><i></i><i></i><i></i><i></i></div>
      </div>
    </TvGrid>
  {:else if panel}
    {@render statePanel(panel)}
  {:else}
    <TvGrid id="lib-grid" scroll="lib-grid" items={grid.shown} key={coverKey} cover={(e) => e.game.cover} listKey={`itch-col:${collection?.id}`} testId="tv-lib-grid">
      {#snippet cell(e)}
        {@const g = shown(e)}
        {@const j = liveJobFor(downloads.entries, g.key)}
        {@const unowned = !e.installable}
        {@const q = unowned ? null : tvQuick(g, status, j)}
        <TvStoreCover
          k={coverKey(e)}
          game={g}
          job={j}
          quick={q}
          ownTag={colTag(e, g, j)}
          dim={unowned}
          al={unowned ? 'Buy on itch.io' : 'Details'}
          testId={`tv-itch-col-cover-${g.store_id}`}
          onA={() => (unowned ? buy(e) : openStoreGame(g.key, g.title))}
          onX={() => quickStore(g, q as Parameters<typeof quickStore>[1])}
        />
      {/snippet}
      {#if grid.state === 'nomatch'}
        <div class="empty" data-testid="tv-lib-empty">
          <h2>{itchColNoMatch(grid.title, query)}</h2>
          Press <Glyph button="Y" /> to change the search.
        </div>
      {/if}
    </TvGrid>
  {/if}
{/if}
