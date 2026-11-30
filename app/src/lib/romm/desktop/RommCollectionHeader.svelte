<script lang="ts">
  // A RomM collection's title row (RommStorefront README § RomM › Platforms
  // and Collections › A collection; prototype `rcRender`): "Family night ·
  // RomM collection" (Favourites: a star after the name), "5 games · 2
  // installed · by admin", the description line (handmade), then the chips:
  // "Smart · <rule>", "Public" (your own public one), "No default emulator:
  // Atari Jaguar" (opens Settings › Systems at that system), "1 not shown"
  // (emulator files; not a link), Backup all N… and Refresh.
  import Icon from '../../Icon.svelte';
  import {
    COL_SUB,
    colChips,
    colCountLine,
    colDescription,
    colHasGames,
    colRefresh,
    NO_EMULATOR_CHIP_TITLE,
    noEmulatorChip,
    type RommColGrid,
  } from '../collections';

  let {
    grid,
    host,
    noEmulator,
    onSystems,
    onBackupAll,
    onRefresh,
  }: {
    grid: RommColGrid;
    host: string;
    /** The systems in the collection with no default emulator. */
    noEmulator: readonly string[];
    onSystems: (system: string) => void;
    onBackupAll: () => void;
    onRefresh: () => void;
  } = $props();

  let c = $derived(grid.collection);
  let chips = $derived(colChips(grid, host));
  let description = $derived(colDescription(grid));
  let listed = $derived(grid.state !== 'loading' && grid.state !== 'fail');
</script>

<header data-testid="library-header" class="title-row">
  <h2 data-testid="library-title">
    {c.name}{#if c.is_favorite}<span class="star" title="Favourites"><Icon name="star" size={14} /></span>{/if}
    <span class="sub">· {COL_SUB}</span>
  </h2>
  <p data-testid="library-count" class="counts">{colCountLine(grid)}</p>
  <div class="chips" data-testid="romm-collection-chips">
    {#if chips.smart}
      <span class="chip" data-testid="romm-collection-smart" title={chips.smart.title}><Icon name="funnel" size={12} />Smart · {chips.smart.rule}</span>
    {/if}
    {#if chips.public}<span class="chip" data-testid="romm-collection-public" title={chips.public.title}>Public</span>{/if}
    {#if listed && noEmulator.length > 0}
      <button class="chip link warn" data-testid="romm-collection-noemu" title={NO_EMULATOR_CHIP_TITLE} onclick={() => onSystems(noEmulator[0])}>
        {noEmulatorChip(noEmulator)}
      </button>
    {/if}
    {#if chips.hidden}<span class="chip" data-testid="romm-collection-hidden" title={chips.hidden.title}>{chips.hidden.text}</span>{/if}
    {#if colHasGames(grid)}
      <button class="chip link backup-all" data-testid="romm-collection-backup-all" onclick={onBackupAll}>Backup all {grid.all.length}…</button>
    {/if}
    {#if colRefresh(grid)}
      <button class="small-btn" data-testid="romm-collection-refresh" onclick={onRefresh}>Refresh</button>
    {/if}
  </div>
  {#if description}<p class="desc" data-testid="romm-collection-description">{description}</p>{/if}
</header>

<style>
  .title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 8px 14px;
  }

  h2 {
    display: inline-flex;
    align-items: baseline;
    gap: 6px;
    margin: 0;
    font-size: 20px;
    font-weight: 600;
    color: var(--text-h);
  }

  .star {
    display: inline-grid;
    place-items: center;
    align-self: center;
    color: var(--warning-text);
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

  /* RommStorefront prototype `.rc-desc`: under the count, the whole width. */
  .desc {
    flex-basis: 100%;
    order: 9;
    margin: -4px 0 0;
    color: var(--text-muted);
    font-size: 12.5px;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }

  /* RommPlatformHeader's chips. */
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

  .chip.link {
    cursor: pointer;
  }

  .chip.link:hover {
    color: var(--text-h);
    border-color: var(--primary);
  }

  .chip.warn {
    border-color: var(--warning);
    color: var(--warning-text);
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
