<script lang="ts">
  // The Library rail's store folders (TVStores README § Library; prototype
  // `libRailHTML`), under Backup drives: one folder per store with its mark
  // and name (A opens and closes it; open by default), Installed and
  // Available under it with their counts. The folder shows `!` when the
  // store needs attention and `off` when it isn't connected but still has
  // games installed; Available's count is a spinner while the owned list
  // loads and `!` while it can't list games. One folder per store shown
  // (`storeRailGroups`: Epic Games, GOG). The RomM group (`romm`) sits among
  // them by name: Amazon Games, Epic Games, GOG, RomM, Steam
  // (`STOREFRONT_ORDER`, TVRommStorefront README). Each folder sits in its own
  // panel; open or closed is the list desktop and TV mode share
  // (`[ui] rail_closed`), and a closed one shows its Installed count.
  import type { Snippet } from 'svelte';
  import { storefrontGroups } from '../tabs/library/libraryRail';
  import { availBlock, storeRailGroups, type StorePart } from '../../gamestores/rail';
  import { storeName } from '../../gamestores/marks';
  import type { StoreSource, StoreStatus } from '../../api';
  import { gameStores } from '../../stores/gameStores.svelte';
  import TvRailRow from '../ui/TvRailRow.svelte';
  import TvStoreMark from './TvStoreMark.svelte';
  import { storeFoldKey, storeRowKey, tvStores } from './storeState.svelte';
  import { toggleRailGroup, uiSettings } from '../../stores/uiSettings.svelte';
  import { railClosedCount } from '../../library/railFold';
  import { ITCH_COLS_FOLD, type ItchColsRail } from '../../gamestores/itchCollections';
  import { isColsSource, parseStoreColKey, storeColsFold, type StoreColsRail } from '../../gamestores/storeCollections';
  import TvColsRail from './TvColsRail.svelte';

  let {
    onSelect,
    romm = undefined,
    cols = null,
    onSelectCols = () => {},
    storeCols = new Map(),
  }: {
    onSelect: (source: StoreSource, part: StorePart) => void;
    romm?: Snippet;
    /** itch.io's Collections row and its collections (TVItchStore README § Collections), while itch.io is connected. */
    cols?: ItchColsRail | null;
    onSelectCols?: (key: string) => void;
    /** Steam's and GOG's Collections rows (TVStores README § Collections: Steam and GOG), by store, while each can list games. */
    storeCols?: Map<string, StoreColsRail>;
  } = $props();

  /** A Steam or GOG collection on show sits in that store's folder. */
  const colsHere = (source: StoreSource) =>
    source === 'itch' ? tvStores.cols !== null : parseStoreColKey(tvStores.colsKey)?.source === source;

  let entries = $derived(storefrontGroups(storeRailGroups(gameStores.statuses, (s) => gameStores.library(s)), !!romm));

  /** `!` (login expired, the tool missing, the owned list failed) or `off` (not connected). */
  function flag(s: StoreStatus | null): '!' | 'off' | null {
    if (!s) return null;
    const b = availBlock(s);
    if (s.connection === 'expired' || b === 'tool' || b === 'error') return '!';
    return s.connection === 'not_connected' ? 'off' : null;
  }
</script>

{#each entries as g (g === 'romm' ? 'romm' : g.source)}
  {#if g === 'romm'}
    {@render romm?.()}
  {:else}
  {@const st = gameStores.status(g.source)}
  {@const f = flag(st)}
  {@const open = !uiSettings.railGroupClosed(g.source)}
  {@const inst = g.rows[0].count}
  <div class="rgrp" class:closed={!open} data-grp={g.source}>
  <TvRailRow
    k={storeFoldKey(g.source)}
    fold={open}
    holdsSel={!open && (tvStores.view?.source === g.source || colsHere(g.source))}
    closedCount={railClosedCount(g.source, inst.kind === 'number' ? inst.n : null)}
    testId={`tv-lib-fold-store-${g.source}`}
    onToggle={() => toggleRailGroup(g.source)}
    ><TvStoreMark source={g.source} />{storeName(g.source)}{#if f}<span class="sflag" class:off={f === 'off'} data-testid={`tv-lib-store-flag-${g.source}`}>{f}</span>{/if}</TvRailRow
  >
  {#if open}
    {#each g.rows as r (r.key)}
      <TvRailRow
        k={storeRowKey(g.source, r.part)}
        sub
        selected={tvStores.viewKey === r.key}
        count={r.count.kind === 'number' ? r.count.n : r.count.kind === 'attention' ? '!' : null}
        countSpin={r.count.kind === 'loading'}
        countWarn={r.count.kind === 'attention'}
        testId={`tv-lib-rail-store-${g.source}-${r.part}`}
        onSelect={() => onSelect(g.source, r.part)}>{r.label}</TvRailRow
      >
    {/each}
    {#if g.source === 'itch' && cols}<TvColsRail rail={cols} fold={ITCH_COLS_FOLD} onSelect={onSelectCols} />{/if}
    {#if isColsSource(g.source) && storeCols.get(g.source)}
      <TvColsRail rail={storeCols.get(g.source)!} fold={storeColsFold(g.source)} onSelect={onSelectCols} />
    {/if}
  {/if}
  </div>
  {/if}
{/each}
