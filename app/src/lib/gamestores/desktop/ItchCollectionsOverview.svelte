<script lang="ts">
  // Library › itch.io › Collections (ItchStore README § Collections ›
  // Overview; prototype `itRenderCols` / `itColTile`): one tile per
  // collection with a strip of its first four covers (collections have no
  // image of their own; an empty one shows the itch.io mark), its title and
  // "4 games · 2 you don’t own · 3 not shown". A tile opens its collection.
  // In their place: "Loading your itch.io collections…" over blank tiles,
  // No collections yet, Collections need an API key, Couldn’t load.
  import { ITCH_COLS_LOADING, itchOverview, itchOverviewPanel, itchTiles, type ItchColAct, type ItchColsState } from '../itchCollections';
  import StorePanel from './StorePanel.svelte';
  import CollectionTile from './CollectionTile.svelte';

  let {
    state,
    showUnowned,
    onOpen,
    onAct,
  }: {
    state: ItchColsState;
    showUnowned: boolean;
    onOpen: (key: string) => void;
    onAct: (act: ItchColAct) => void;
  } = $props();

  let view = $derived(itchOverview(state));
  let panel = $derived(itchOverviewPanel(state, 'desktop'));
  let tiles = $derived(view === 'ok' ? itchTiles(state, showUnowned) : []);
</script>

{#if view === 'loading'}
  <div class="loading" data-testid="itch-collections-loading">
    <p class="loading-line"><span class="spin"></span>{ITCH_COLS_LOADING}</p>
    <div class="tiles" aria-hidden="true">
      {#each [0, 1, 2] as i (i)}<div class="tile skel"></div>{/each}
    </div>
  </div>
{:else if panel}
  <StorePanel panel={{ ...panel, kind: 'panel' }} source="itch" {onAct} />
{:else}
  <div class="tiles" data-testid="itch-collection-tiles">
    {#each tiles as t (t.id)}
      <CollectionTile source="itch" name={t.title} covers={t.covers} line={t.line} testId={t.testId} onOpen={() => onOpen(t.key)} />
    {/each}
  </div>
{/if}

<style>
  /* ItchStore prototype `.it-tiles`, `.it-tile`, `.it-strip`. */
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: var(--gutter);
    margin: var(--gutter) 2px 0;
  }

  .tile.skel {
    min-height: 118px;
    padding: 10px 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--r-row);
    background: linear-gradient(var(--field), var(--field)), var(--panel);
  }

  /* StorePanel's loading line. */
  .loading-line {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: calc(var(--gutter) * 2) 2px 0;
    color: var(--text-muted);
    font-size: 13px;
  }

  .spin {
    display: inline-block;
    width: 10px;
    height: 10px;
    box-sizing: border-box;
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
