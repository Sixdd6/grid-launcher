<script lang="ts">
  // Library › itch.io › Collections (ItchStore README § Collections ›
  // Overview; prototype `itRenderCols` / `itColTile`): one tile per
  // collection with a strip of its first four covers (collections have no
  // image of their own; an empty one shows the itch.io mark), its title and
  // "4 games · 2 you don’t own · 3 not shown". A tile opens its collection.
  // In their place: "Loading your itch.io collections…" over blank tiles,
  // No collections yet, Collections need an API key, Couldn’t load.
  import { ITCH_COLS_LOADING, itchOverview, itchOverviewPanel, itchTiles, type ItchColAct, type ItchColsState } from '../itchCollections';
  import StoreMark from './StoreMark.svelte';
  import StorePanel from './StorePanel.svelte';
  import ItchStripCell from './ItchStripCell.svelte';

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
      <button class="tile" data-testid={t.testId} onclick={() => onOpen(t.key)}>
        <span class="strip" class:none={t.covers.length === 0}>
          {#if t.covers.length === 0}
            <StoreMark source="itch" size="lg" />
          {:else}
            {#each t.covers as c, i (i)}<ItchStripCell cover={c} />{/each}
          {/if}
        </span>
        <b>{t.title}</b>
        <span class="note">{t.line}</span>
      </button>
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

  .tile {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 10px 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--r-row);
    /* A tile sits straight on the art: the panel floor, so its text keeps
       AA over any background image (app.css "Surface levels"). */
    background: var(--panel);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .tile:hover {
    border-color: var(--line-strong);
    background: linear-gradient(var(--field), var(--field)), var(--panel);
  }

  .tile:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .tile b {
    color: var(--text-h);
    font-size: 14px;
  }

  .tile .note {
    font-size: 12px;
    color: var(--text-muted);
  }

  .tile.skel {
    min-height: 118px;
    cursor: default;
    background: linear-gradient(var(--field), var(--field)), var(--panel);
  }

  .strip {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 3px;
    width: 100%;
    height: 64px;
    margin-bottom: 4px;
    border-radius: calc(var(--r-row) - 2px);
    overflow: hidden;
    background: var(--field);
  }

  .strip.none {
    grid-template-columns: 1fr;
    place-items: center;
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
