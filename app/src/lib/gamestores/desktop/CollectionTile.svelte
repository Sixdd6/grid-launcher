<script lang="ts">
  // One collection tile in a store's Collections overview (ItchStore
  // prototype `itColTile`, GameStores prototype `scTile`): a strip of its
  // first four covers (an empty one shows the store's mark), its name with
  // its marks, its line and an optional second line. On the panel floor, so
  // it reads over background art in light and dark. itch.io, Steam and GOG
  // share it.
  import type { StoreSource } from '../../api';
  import Icon from '../../Icon.svelte';
  import StoreMark from './StoreMark.svelte';
  import ItchStripCell from './ItchStripCell.svelte';

  let {
    source,
    name,
    covers,
    line,
    sub = '',
    star = false,
    dynamic = false,
    hidden = false,
    testId,
    onOpen,
  }: {
    source: StoreSource;
    name: string;
    covers: string[];
    line: string;
    sub?: string;
    /** Steam's Favorites. */
    star?: boolean;
    /** A Steam dynamic collection: the line starts with the funnel and "Dynamic". */
    dynamic?: boolean;
    /** Hidden games: the eye-off after the name, the strip a little desaturated. */
    hidden?: boolean;
    testId: string;
    onOpen: () => void;
  } = $props();
</script>

<button class="tile" class:hid={hidden} data-testid={testId} onclick={onOpen}>
  <span class="strip" class:none={covers.length === 0}>
    {#if covers.length === 0}
      <StoreMark {source} size="lg" />
    {:else}
      {#each covers as c, i (i)}<ItchStripCell cover={c} />{/each}
    {/if}
  </span>
  <b
    >{name}{#if star}<span class="mk star" title="Favorites"><Icon name="star" size={12} /></span>{/if}{#if hidden}<span class="mk"
        ><Icon name="eyeOff" size={12} /></span
      >{/if}</b
  >
  <span class="note"
    >{#if dynamic}<span class="dyn" data-testid={`${testId}-dynamic`}><Icon name="funnel" size={12} />Dynamic</span><span>·</span>{/if}<span>{line}</span></span
  >
  {#if sub}<span class="note">{sub}</span>{/if}
</button>

<style>
  /* ItchStore prototype `.it-tile`, `.it-strip`; GameStores `.sc-tile`. */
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

  .tile .note {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    font-size: 12px;
    color: var(--text-muted);
  }

  .mk {
    display: inline-grid;
    place-items: center;
    color: var(--text-muted);
  }

  .mk.star {
    color: var(--warning-text);
  }

  .dyn {
    display: inline-flex;
    align-items: center;
    gap: 3px;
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

  .tile.hid .strip :global(img) {
    filter: saturate(0.55);
  }
</style>
