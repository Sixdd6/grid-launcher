<script lang="ts">
  // itch.io's Collections row and the collections nested under it, in the
  // itch.io folder (TVItchStore README § Collections › Rail; prototype
  // `libRailHTML` "Collections"). Focus on Collections shows the overview
  // (as focus on any rail row shows its view), except while its closed list
  // holds the open collection; A opens or closes the list ("Close" /
  // "Open"), Right goes into the overview. Loading: a spinner for the
  // count; can't load: "!"; browser sign-in: no chevron, no count, no rows
  // (A then goes in, like Right). The nested rows are alphabetical with
  // counts that follow LT; closed or open is the list desktop and TV share
  // (`itch:collections` in `[ui] rail_closed`).
  import { ITCH_COLS_FOLD, ITCH_COLS_KEY, type ItchColsRail } from '../../gamestores/itchCollections';
  import { toggleRailGroup } from '../../stores/uiSettings.svelte';
  import { tvf } from '../focus/actions';
  import { railOpen } from '../nav.svelte';
  import TvIcon from '../ui/TvIcon.svelte';

  let { rail, onSelect }: { rail: ItchColsRail; onSelect: (key: string) => void } = $props();

  let row = $derived(rail.row);
  let drawn = $derived(row.chevron && row.open ? rail.nested : []);
  /** The closed list holds the open collection: its name after "Collections". */
  let held = $derived(row.holds !== null ? (rail.nested.find((n) => n.selected)?.label ?? null) : null);
</script>

{#snippet count(c: ItchColsRail['row']['count'], testId: string)}
  {#if c?.kind === 'loading'}<span class="n" data-testid={testId}><span class="sspin" aria-label="Loading"></span></span>
  {:else if c?.kind === 'attention'}<span class="n warn" data-testid={testId}>!</span>
  {:else if c?.kind === 'number'}<span class="n" data-testid={testId}>{c.n}</span>{/if}
{/snippet}

<button
  class="ri sub tit-colrow"
  class:sel={row.selected || held !== null}
  class:holds={held !== null}
  data-k={`r-${ITCH_COLS_KEY}`}
  data-al={row.chevron ? (row.open ? 'Close' : 'Open') : 'Open'}
  data-rail-open
  data-holds-sel={held !== null ? '' : undefined}
  aria-expanded={row.chevron ? row.open : undefined}
  aria-current={row.selected ? 'true' : undefined}
  data-testid="tv-lib-rail-itch-collections"
  use:tvf={{
    a: row.chevron ? () => toggleRailGroup(ITCH_COLS_FOLD) : railOpen,
    focus: () => {
      if (held === null) onSelect(ITCH_COLS_KEY);
    },
  }}
>
  <span class="chev" class:open={row.chevron && row.open}>{#if row.chevron}<TvIcon name="chevronRight" px={14} />{/if}</span>Collections{#if held !== null}<span class="holds">· {held}</span>{/if}{@render count(row.count, 'tv-lib-rail-count-itch-collections')}
</button>
{#each drawn as n (n.key)}
  <button
    class="ri sub tit-colsub"
    class:sel={n.selected}
    data-k={`r-${n.key}`}
    data-al="Open"
    data-rail-open
    aria-current={n.selected ? 'true' : undefined}
    data-testid={`tv-lib-rail-itch-collection-${n.id}`}
    use:tvf={{ a: railOpen, focus: () => onSelect(n.key) }}
  >
    {n.label}{@render count(n.count, `tv-lib-rail-count-itch-collection-${n.id}`)}
  </button>
{/each}
