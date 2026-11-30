<script lang="ts">
  // The title row of Library › Steam / GOG › Collections and of one
  // collection (GameStores README § Collections: Steam and GOG; prototype
  // `scRender` and `renderLibrary`'s description line): "Steam ·
  // Collections" with its count line and Refresh, or "Cozy evenings ·
  // Steam collection" (Favorites with its star; "Hidden games · Steam") with
  // its count line, the description line (a dynamic one's, Hidden games'
  // how to unhide), the Dynamic and "2 not shown" chips (not links), Open
  // Steam / Open GOG.com on Hidden games, and Refresh.
  import type { StoreCollection } from '../../api';
  import Icon from '../../Icon.svelte';
  import {
    colChips,
    colCount,
    colDescription,
    colsOverviewCount,
    colsOverviewRefresh,
    colsOverviewTitle,
    colTitle,
    DYNAMIC_LINE,
    notShownTitle,
    type ColsSource,
    type StoreColGrid,
    type StoreColsOverview,
    type StoreColsState,
  } from '../storeCollections';

  let {
    source,
    state,
    view,
    collection,
    grid,
    updatedAt,
    now,
    onRefresh,
    onOpenStore,
  }: {
    source: ColsSource;
    state: StoreColsState;
    view: StoreColsOverview;
    /** The open collection; `null` on the overview. */
    collection: StoreCollection | null;
    grid: StoreColGrid | null;
    /** When GOG's list last loaded (its "updated" time). */
    updatedAt: number;
    now: number;
    onRefresh: () => void;
    onOpenStore: () => void;
  } = $props();

  let head = $derived(collection ? colTitle(source, collection) : null);
  let chips = $derived(grid ? colChips(source, grid) : null);
  let desc = $derived(collection ? colDescription(source, collection) : '');
  let refresh = $derived(collection ? true : colsOverviewRefresh(view));
</script>

<header data-testid="library-header" class="title-row">
  {#if collection && head && grid}
    <h2 data-testid="library-title">
      {head.title}{#if head.star}<span class="star" title="Favorites"><Icon name="star" size={14} /></span>{/if}
      <span class="sub">· {head.sub}</span>
    </h2>
    <p data-testid="library-count" class="counts">{colCount(source, grid, updatedAt, now)}</p>
  {:else}
    {@const t = colsOverviewTitle(source)}
    <h2 data-testid="library-title">{t.title} <span class="sub">· {t.sub}</span></h2>
    <p data-testid="library-count" class="counts">{colsOverviewCount(source, view, state, updatedAt, now)}</p>
  {/if}
  <div class="chips" data-testid="store-header-chips">
    {#if chips?.dynamic}<span class="chip" data-testid="store-collection-dynamic" title={DYNAMIC_LINE}><Icon name="funnel" size={12} />Dynamic</span>{/if}
    {#if chips?.notShown}<span class="chip" data-testid="store-collection-not-shown" title={notShownTitle(source)}>{chips.notShown}</span>{/if}
    {#if chips?.open}<button class="small-btn" data-testid="store-collection-open-store" onclick={onOpenStore}>{chips.open}</button>{/if}
    {#if refresh}<button class="small-btn" data-testid="store-collections-refresh" onclick={onRefresh}>Refresh</button>{/if}
  </div>
  {#if desc}<p class="desc" data-testid="store-collection-desc">{desc}</p>{/if}
</header>

<style>
  /* StoreViewHeader's title row; RommStorefront prototype `.rc-desc`. */
  .title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 8px 14px;
  }

  h2 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
    color: var(--text-h);
  }

  .sub {
    color: var(--text-muted);
    font-weight: 400;
  }

  .star {
    display: inline-grid;
    place-items: center;
    margin-left: 6px;
    color: var(--warning-text);
    vertical-align: 1px;
  }

  .counts {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .desc {
    flex-basis: 100%;
    margin: 0;
    font-size: 12.5px;
    color: var(--text-muted);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font: inherit;
    font-size: 11px;
    padding: 4px 10px;
    border-radius: var(--r-pill);
    border: 1px solid var(--line-strong);
    background: transparent;
    color: var(--text-muted);
    white-space: nowrap;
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
    white-space: nowrap;
  }

  .small-btn:hover {
    background: var(--surface);
  }
</style>
