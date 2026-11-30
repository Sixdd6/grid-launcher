<script lang="ts">
  // Library › Steam / GOG › Collections (GameStores README § Collections:
  // Steam and GOG › Overview; prototype `scRender`'s overview): one tile per
  // collection on the panel floor, then Hidden games' tile apart after a
  // hairline, and GOG's line about GOG Galaxy's tags. In their place: the
  // reading / loading line over blank tiles, No collections yet (Refresh,
  // Open Steam / Open GOG.com), the no-collections line above Hidden games,
  // Steam isn't installed, Sign in to Steam on this computer, Couldn't read
  // / load, and the search's no-match line.
  import type { StoreStatus } from '../../api';
  import { gameStores } from '../../stores/gameStores.svelte';
  import {
    colsLoadingLine,
    colsNoMatch,
    colsNoneHidLine,
    colsOverviewPanel,
    colsTiles,
    GOG_GALAXY_LINE,
    type ColsSource,
    type StoreColAct,
    type StoreColsOverview,
    type StoreColsState,
  } from '../storeCollections';
  import CollectionTile from './CollectionTile.svelte';
  import StorePanel from './StorePanel.svelte';

  let {
    source,
    status,
    state,
    view,
    query,
    onOpen,
    onAct,
  }: {
    source: ColsSource;
    status: StoreStatus | null;
    state: StoreColsState;
    view: StoreColsOverview;
    query: string;
    onOpen: (key: string) => void;
    onAct: (act: StoreColAct) => void;
  } = $props();

  let panel = $derived(colsOverviewPanel(source, view, status, 'desktop'));
  let tiles = $derived(view === 'ok' || view === 'nonehid' ? colsTiles(source, state, (k) => gameStores.game(k), query) : { tiles: [], hidden: null });
  let noMatch = $derived((view === 'ok' || view === 'nonehid') && query.trim() !== '' && tiles.tiles.length === 0 && tiles.hidden === null);
</script>

{#if view === 'loading'}
  <div data-testid={`${source}-collections-loading`}>
    <p class="loading-line"><span class="spin"></span>{colsLoadingLine(source)}</p>
    <div class="tiles" aria-hidden="true">
      {#each [0, 1, 2] as i (i)}<div class="skel"></div>{/each}
    </div>
  </div>
{:else if panel}
  <StorePanel panel={{ ...panel, kind: 'panel' }} {source} {onAct} />
{:else if noMatch}
  <p data-testid="library-empty" class="line">{colsNoMatch(query)}</p>
{:else}
  {#if view === 'nonehid'}
    <p class="line" data-testid={`${source}-collections-nonehid`}>{colsNoneHidLine(source, 'desktop')}</p>
  {:else if tiles.tiles.length > 0}
    <div class="tiles" data-testid={`${source}-collection-tiles`}>
      {#each tiles.tiles as t (t.id)}
        <CollectionTile {source} name={t.name} covers={t.covers} line={t.line} sub={t.sub} star={t.star} dynamic={t.dynamic} testId={t.testId} onOpen={() => onOpen(t.key)} />
      {/each}
    </div>
  {/if}
  {#if tiles.hidden}
    {@const h = tiles.hidden}
    <div class="tiles hidrow" class:alone={view === 'nonehid' || tiles.tiles.length === 0}>
      <CollectionTile {source} name={h.name} covers={h.covers} line={h.line} sub={h.sub} hidden testId={h.testId} onOpen={() => onOpen(h.key)} />
    </div>
  {/if}
  {#if source === 'gog'}
    <p class="line foot" data-testid="gog-collections-galaxy">{GOG_GALAXY_LINE}</p>
  {/if}
{/if}

<style>
  /* GameStores prototype `.sc-tiles`, `.sc-hidrow`, `.sc-foot`, `.rc-noown`. */
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: var(--gutter);
    margin: var(--gutter) 2px 0;
  }

  .tiles.hidrow {
    margin-top: calc(var(--gutter) * 1.4);
    padding-top: calc(var(--gutter) * 1.4);
    border-top: 1px solid var(--line);
  }

  .tiles.hidrow.alone {
    border-top: 0;
    padding-top: 0;
    margin-top: var(--gutter);
  }

  .skel {
    min-height: 118px;
    border: 1px solid var(--line);
    border-radius: var(--r-row);
    background: linear-gradient(var(--field), var(--field)), var(--panel);
  }

  /* The muted panel lines: none-with-hidden, no match, GOG Galaxy. */
  .line {
    justify-self: start;
    width: fit-content;
    margin: var(--gutter) 2px 0;
    padding: 8px 12px;
    border-radius: var(--r-row);
    background: var(--panel);
    color: var(--text-muted);
    font-size: 13px;
  }

  .line.foot {
    padding: 6px 10px;
    font-size: 12px;
  }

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
