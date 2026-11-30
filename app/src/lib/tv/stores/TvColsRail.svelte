<script lang="ts" module>
  import type { StoreCount } from '../../gamestores/rail';

  type Row = { key: string; label: string; count: StoreCount | null; testId: string; countTestId: string };
  type Nested = Row & {
    selected: boolean;
    marks?: { star: boolean; smart: boolean; hidden: boolean };
    separator?: boolean;
  };
  export type TvColsRailModel = {
    row: Row & { chevron: boolean; open: boolean; selected: boolean; holds: string | null };
    nested: Nested[];
  };
</script>

<script lang="ts">
  // A store's Collections row and the rows nested under it, in its folder:
  // itch.io's (TVItchStore README § Collections › Rail), Steam's and GOG's
  // (TVStores README § Collections: Steam and GOG; prototype
  // `tvstore_col.js`). Focus on Collections shows the overview (as focus on
  // any rail row shows its view), except while its closed list holds the
  // open collection ("Collections · Cozy evenings"); A opens or closes the
  // list ("Close" / "Open"), Right goes into the overview. Loading: a
  // spinner for the count; can't read or load: "!"; nothing to fold: no
  // chevron and A goes in, like Right. The nested rows carry their counts
  // and marks (Steam's Favorites star, a dynamic one's funnel, Hidden games'
  // eye-off after a hairline). Closed or open is the list desktop and TV
  // share (`[ui] rail_closed`).
  import type { RailFoldId } from '../../library/railFold';
  import { toggleRailGroup } from '../../stores/uiSettings.svelte';
  import { tvf } from '../focus/actions';
  import { railOpen } from '../nav.svelte';
  import TvIcon from '../ui/TvIcon.svelte';

  let { rail, fold, onSelect }: { rail: TvColsRailModel; fold: RailFoldId; onSelect: (key: string) => void } = $props();

  const tid = (testId: string) => testId.replace(/^library-rail-/, 'tv-lib-rail-');
  let row = $derived(rail.row);
  let drawn = $derived(row.chevron && row.open ? rail.nested : []);
  /** The closed list holds the open collection: its name after "Collections". */
  let held = $derived(row.holds !== null ? (rail.nested.find((n) => n.selected)?.label ?? null) : null);
</script>

{#snippet count(c: StoreCount | null, testId: string)}
  {#if c?.kind === 'loading'}<span class="n" data-testid={tid(testId)}><span class="sspin" aria-label="Loading"></span></span>
  {:else if c?.kind === 'attention'}<span class="n warn" data-testid={tid(testId)}>!</span>
  {:else if c?.kind === 'number'}<span class="n" data-testid={tid(testId)}>{c.n}</span>{/if}
{/snippet}

<button
  class="ri sub tit-colrow"
  class:sel={row.selected || held !== null}
  class:holds={held !== null}
  data-k={`r-${row.key}`}
  data-al={row.chevron ? (row.open ? 'Close' : 'Open') : 'Open'}
  data-rail-open
  data-holds-sel={held !== null ? '' : undefined}
  aria-expanded={row.chevron ? row.open : undefined}
  aria-current={row.selected ? 'true' : undefined}
  data-testid={tid(row.testId)}
  use:tvf={{
    a: row.chevron ? () => toggleRailGroup(fold) : railOpen,
    focus: () => {
      if (held === null) onSelect(row.key);
    },
  }}
>
  <span class="chev" class:open={row.chevron && row.open}>{#if row.chevron}<TvIcon name="chevronRight" px={14} />{/if}</span>{row.label}{#if held !== null}<span class="holds">· {held}</span>{/if}{@render count(row.count, row.countTestId)}
</button>
{#each drawn as n (n.key)}
  {#if n.separator}
    <!-- Not a row: Down moves straight to Hidden games. -->
    <div class="ri-empty tsc-sep" role="separator" aria-label="Hidden games"></div>
  {/if}
  <button
    class="ri sub tit-colsub"
    class:sel={n.selected}
    data-k={`r-${n.key}`}
    data-al="Open"
    data-rail-open
    aria-current={n.selected ? 'true' : undefined}
    data-testid={tid(n.testId)}
    use:tvf={{ a: railOpen, focus: () => onSelect(n.key) }}
  >
    {n.label}{#if n.marks?.star}<span class="trc-mark star" aria-label="Favorites"><TvIcon name="star" px={14} /></span>{/if}{#if n.marks?.smart}<span
        class="trc-mark"
        aria-label="Dynamic collection"><TvIcon name="funnel" px={15} /></span
      >{/if}{#if n.marks?.hidden}<span class="trc-mark" aria-label="Hidden games"><TvIcon name="eyeOff" px={15} /></span>{/if}{@render count(n.count, n.countTestId)}
  </button>
{/each}
