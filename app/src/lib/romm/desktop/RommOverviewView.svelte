<script lang="ts">
  // Library › RomM › Platforms and Library › RomM › Collections
  // (RommStorefront README § RomM › Platforms and Collections, decisions 14,
  // 16–21, 24; prototype `rpRender` / `rcRender`). Platforms: "RomM ·
  // Platforms", "10 platforms · 47 games on RomM", Settings › Systems, one
  // tile per platform (cover strip, name, "4 games on RomM · 1 installed",
  // "No default emulator"). Collections: "RomM · Collections", "6 yours · 3
  // public · updated 2 min ago", Refresh, then the Yours and Public groups of
  // tiles (own cover or cover strip or the RomM mark, name with the
  // Favourites star, "Smart · 5 games · by admin", the rule or description),
  // or a state in their place: loading, no collections (Refresh, Open RomM),
  // only public ("None of your own yet…"), can't load (Retry). Search filters
  // the tiles; no Sort, no Select. A tile opens its platform or collection.
  import type { InstalledGame, Platform } from '../../api';
  import FoldingHeader from '../../FoldingHeader.svelte';
  import Icon from '../../Icon.svelte';
  import { CARD_SIZES, cardSizeLabel, type CardSize } from '../../cards/size';
  import { setCardSize, uiSettings } from '../../stores/uiSettings.svelte';
  import StorePanel from '../../gamestores/desktop/StorePanel.svelte';
  import {
    COLS_LOADING,
    COLS_TITLE,
    colMatches,
    colsNoMatch,
    colsOverview,
    colsOverviewCount,
    colsOverviewPanel,
    colsOverviewRefresh,
    colTile,
    NO_EMULATOR_LINE,
    NONE_OF_YOUR_OWN,
    PLATFORMS_TITLE,
    platformsNoMatch,
    publicNote,
    SYSTEMS_BUTTON,
    type RommColAct,
    type RommColTile,
  } from '../collections';
  import { matchingTiles, platformsOverviewCount, platformTiles } from '../platformsOverview';
  import type { RommRailRow } from '../rail';
  import { ensurePlatformCovers, rommCols } from '../../stores/rommCollections.svelte';
  import RommMark from '../RommMark.svelte';
  import RommStripCell from '../RommStripCell.svelte';

  let {
    mode,
    platformRows,
    installedRows,
    platforms,
    defaults,
    host,
    now,
    onOpen,
    onAct,
    onSystems,
  }: {
    mode: 'platforms' | 'collections';
    /** The Platforms row's nested platform rows. */
    platformRows: readonly RommRailRow[];
    installedRows: readonly InstalledGame[];
    platforms: readonly Platform[];
    defaults: Record<string, string>;
    host: string;
    now: number;
    /** A tile: its platform's or collection's rail key. */
    onOpen: (key: string) => void;
    onAct: (act: RommColAct) => void;
    onSystems: () => void;
  } = $props();

  let search = $state('');
  let folded = $state(false);
  let scrollEl = $state<HTMLElement | null>(null);
  let st = $derived(rommCols.state);

  // ---- Platforms
  $effect(() => {
    if (mode !== 'platforms') return;
    ensurePlatformCovers(platformRows.flatMap((r) => (r.platform ? [r.platform.id] : [])));
  });
  let pTiles = $derived(mode === 'platforms' ? platformTiles(platformRows, installedRows, platforms, (id) => rommCols.covers(id), defaults) : []);
  let pShown = $derived(matchingTiles(pTiles, search));

  // ---- Collections
  let view = $derived(colsOverview(st));
  let panel = $derived(colsOverviewPanel(st, 'desktop', host));
  let own = $derived(st.own.filter((c) => colMatches(st, c, search)).map((c) => colTile(st, c, platforms)));
  let pub = $derived(st.public.filter((c) => colMatches(st, c, search)).map((c) => colTile(st, c, platforms)));

  // A new overview starts with a fresh search.
  $effect(() => {
    void mode;
    search = '';
  });

  let placeholder = $derived(folded ? (mode === 'platforms' ? 'Search platforms…' : 'Search collections…') : 'Search by title');

  function onSizeChange(e: Event) {
    setCardSize('library', (e.currentTarget as HTMLSelectElement).value as CardSize).catch(() => {});
  }

  function onSearchKey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    (e.currentTarget as HTMLInputElement).blur();
  }
</script>

{#snippet strip(covers: readonly string[], one: boolean)}
  <span class="strip" class:one class:none={covers.length === 0}>
    {#if covers.length === 0}
      <RommMark size="lg" />
    {:else}
      {#each covers as c, i (i)}<RommStripCell cover={c} />{/each}
    {/if}
  </span>
{/snippet}

{#snippet colTileOf(t: RommColTile)}
  <button class="tile" data-testid={t.testId} onclick={() => onOpen(t.key)}>
    {@render strip(t.covers, t.one)}
    <b>{t.name}{#if t.star}<span class="mark star" title="Favourites"><Icon name="star" size={12} /></span>{/if}</b>
    <span class="note">{#if t.smart}<span class="smart"><Icon name="funnel" size={12} />Smart</span><span>·</span>{/if}<span>{t.line}</span></span>
    {#if t.sub}<span class="note sub">{t.sub}</span>{/if}
  </button>
{/snippet}

<div data-testid={mode === 'platforms' ? 'romm-platforms-view' : 'romm-collections-view'} class="body">
  <FoldingHeader testId="library-head" scroller={scrollEl} resetKey={mode} bind:folded>
    {#snippet title()}
      <header data-testid="library-header" class="title-row">
        {#if mode === 'platforms'}
          <h2 data-testid="library-title">{PLATFORMS_TITLE.title} <span class="sub">· {PLATFORMS_TITLE.sub}</span></h2>
          <p data-testid="library-count" class="counts">{platformsOverviewCount(platformRows)}</p>
          <div class="chips">
            <button class="small-btn" data-testid="romm-platforms-systems" onclick={onSystems}>{SYSTEMS_BUTTON}</button>
          </div>
        {:else}
          <h2 data-testid="library-title">{COLS_TITLE.title} <span class="sub">· {COLS_TITLE.sub}</span></h2>
          <p data-testid="library-count" class="counts">{colsOverviewCount(st, now, host)}</p>
          <div class="chips">
            {#if colsOverviewRefresh(st)}
              <button class="small-btn" data-testid="romm-collections-refresh" onclick={() => onAct('refresh')}>Refresh</button>
            {/if}
          </div>
        {/if}
      </header>
    {/snippet}
    {#snippet toolbar()}
      <div class="toolbar">
        <input
          data-testid="library-search"
          class="search"
          type="search"
          {placeholder}
          aria-label={mode === 'platforms' ? 'Search platforms' : 'Search collections'}
          bind:value={search}
          onkeydown={onSearchKey}
        />
        <label class="control">
          <span>Size</span>
          <select data-testid="library-size" value={uiSettings.cardSizeLibrary} onchange={onSizeChange}>
            {#each CARD_SIZES as option (option)}
              <option value={option}>{cardSizeLabel(option)}</option>
            {/each}
          </select>
        </label>
      </div>
    {/snippet}
  </FoldingHeader>

  <div class="scroller" bind:this={scrollEl}>
    {#if mode === 'platforms'}
      {#if pShown.length === 0}
        <p data-testid="library-empty" class="empty panel">{platformsNoMatch(search)}</p>
      {:else}
        <div class="tiles" data-testid="romm-platform-tiles">
          {#each pShown as t (t.key)}
            <button class="tile" data-testid={t.testId} onclick={() => onOpen(t.key)}>
              {@render strip(t.covers, false)}
              <b>{t.label}</b>
              <span class="note">{t.line}</span>
              {#if t.noEmulator}<span class="note warn">{NO_EMULATOR_LINE}</span>{/if}
            </button>
          {/each}
        </div>
      {/if}
    {:else if view === 'loading'}
      <div data-testid="romm-collections-loading">
        <p class="loading-line"><span class="spin"></span>{COLS_LOADING}</p>
        <div class="tiles" aria-hidden="true">
          {#each [0, 1, 2] as i (i)}<div class="tile skel"></div>{/each}
        </div>
      </div>
    {:else if panel}
      <StorePanel panel={{ ...panel, kind: 'panel' }} {onAct}>
        {#snippet mark()}<RommMark size="lg" />{/snippet}
      </StorePanel>
    {:else if own.length === 0 && pub.length === 0}
      <p data-testid="library-empty" class="empty panel">{colsNoMatch(search)}</p>
    {:else}
      {#if st.own.length === 0}
        <p class="noown panel" data-testid="romm-collections-none-own">{NONE_OF_YOUR_OWN}</p>
      {:else if own.length > 0}
        <section class="group" aria-label="Yours" data-testid="romm-collections-yours">
          <!-- On its own small panel: never bare text on the art. -->
          <div class="ghead panel scrolls"><h3 class="gh">Yours<span class="gn">{own.length}</span></h3></div>
          <div class="tiles">
            {#each own as t (t.key)}{@render colTileOf(t)}{/each}
          </div>
        </section>
      {/if}
      {#if pub.length > 0}
        <section class="group" aria-label="Public" data-testid="romm-collections-public">
          <div class="ghead panel scrolls">
            <h3 class="gh">Public<span class="gn">{pub.length}</span></h3>
            <p class="gnote">{publicNote(host, 'desktop')}</p>
          </div>
          <div class="tiles">
            {#each pub as t (t.key)}{@render colTileOf(t)}{/each}
          </div>
        </section>
      {/if}
    {/if}
  </div>
</div>

<style>
  /* RommServerView's body: the header floats over the scroller's top. */
  .body {
    position: relative;
    flex: 1 1 auto;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .scroller {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    overflow-anchor: none;
    box-sizing: border-box;
    padding-top: var(--head-h, 116px);
    scroll-padding-top: var(--head-clear, 64px);
  }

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

  .toolbar {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .search {
    flex: 1 1 240px;
    min-width: 120px;
    font: inherit;
    height: var(--control-h);
    box-sizing: border-box;
    padding: 0 10px;
    border-radius: var(--r-control);
    border: 1px solid var(--line-strong);
    background: var(--field);
    color: var(--text-h);
  }

  .control {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    color: var(--text-muted);
  }

  .control select {
    font: inherit;
    font-size: 12px;
    height: var(--control-h);
    box-sizing: border-box;
    padding: 0 8px;
    border-radius: var(--r-control);
    border: 1px solid var(--line-strong);
    background: var(--field);
    color: var(--text-h);
  }

  .empty {
    align-self: flex-start;
    margin: var(--gutter) 0 0;
    padding: 10px 14px;
    color: var(--text-muted);
    font-size: 14px;
  }

  /* RommStorefront prototype `.rc-group`, `.rc-gh`, `.rc-gn`, `.rc-gnote`, `.rc-noown`. */
  .group {
    margin-top: var(--gutter);
  }

  .group + .group {
    margin-top: calc(var(--gutter) * 1.6);
  }

  .ghead {
    display: inline-flex;
    flex-direction: column;
    margin: 0 2px;
    padding: 6px 12px;
  }

  .gh {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-h);
  }

  .gn {
    font-size: 12px;
    font-weight: 400;
    color: var(--text-muted);
  }

  .gnote {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .noown {
    align-self: stretch;
    margin: var(--gutter) 0 0;
    padding: 10px 12px;
    color: var(--text-muted);
    font-size: 13px;
  }

  /* RommStorefront prototype `.rc-tiles`, `.rc-tile`, `.rc-strip` (the
     itch.io Collections' tiles). */
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: var(--gutter);
    margin: 10px 2px 0;
  }

  .scroller > .tiles {
    margin-top: var(--gutter);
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
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--text-h);
    font-size: 14px;
  }

  .note {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
    font-size: 12px;
    color: var(--text-muted);
  }

  .note.sub {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .note.warn {
    color: var(--warning-text);
  }

  .smart {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--text);
    font-weight: 600;
  }

  .mark {
    display: inline-grid;
    place-items: center;
    color: var(--text-muted);
  }

  .mark.star {
    color: var(--warning-text);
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

  .strip.one,
  .strip.none {
    grid-template-columns: 1fr;
    place-items: center;
  }

  .strip.one :global(.cell) {
    width: 100%;
    height: 100%;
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
