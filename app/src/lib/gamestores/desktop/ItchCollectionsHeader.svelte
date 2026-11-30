<script lang="ts">
  // The title row of Library › itch.io › Collections and of one collection
  // (ItchStore README § Collections; prototype `itRenderCols`): "itch.io ·
  // Collections" with its count line and Refresh, or "Cozy picks · itch.io
  // collection" with its count line, the "3 not shown" chip (not a link,
  // designer decision 20) and Refresh.
  import type { ItchCollection } from '../../api';
  import {
    ITCH_COL_SUB,
    ITCH_COLS_TITLE,
    itchColCount,
    itchColHiddenChip,
    itchColRefresh,
    itchOverviewCount,
    itchOverviewRefresh,
    type ItchColGrid,
    type ItchColsState,
  } from '../itchCollections';

  let {
    state,
    collection,
    grid,
    showUnowned,
    now,
    onRefresh,
  }: {
    state: ItchColsState;
    /** The open collection; `null` on the overview. */
    collection: ItchCollection | null;
    grid: ItchColGrid | null;
    showUnowned: boolean;
    now: number;
    onRefresh: () => void;
  } = $props();

  let chip = $derived(grid ? itchColHiddenChip(grid) : null);
  let refresh = $derived(collection ? grid !== null && itchColRefresh(grid) : itchOverviewRefresh(state));
</script>

<header data-testid="library-header" class="title-row">
  {#if collection}
    <h2 data-testid="library-title">{collection.title} <span class="sub">· {ITCH_COL_SUB}</span></h2>
    <p data-testid="library-count" class="counts">{grid ? itchColCount(grid, showUnowned, state.refreshedAt, now) : 'Loading…'}</p>
  {:else}
    <h2 data-testid="library-title">{ITCH_COLS_TITLE.title} <span class="sub">· {ITCH_COLS_TITLE.sub}</span></h2>
    <p data-testid="library-count" class="counts">{itchOverviewCount(state, now)}</p>
  {/if}
  <div class="chips" data-testid="store-header-chips">
    {#if chip}<span class="chip" data-testid="itch-collection-hidden" title={chip.title}>{chip.text}</span>{/if}
    {#if refresh}<button class="small-btn" data-testid="itch-collections-refresh" onclick={onRefresh}>Refresh</button>{/if}
  </div>
</header>

<style>
  /* StoreViewHeader's title row. */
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

  .counts {
    margin: 0;
    font-size: 12px;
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
