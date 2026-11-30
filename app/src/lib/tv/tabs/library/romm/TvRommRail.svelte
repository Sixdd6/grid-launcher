<script lang="ts">
  // The Library rail's RomM group (TVRommStorefront README § Library › RomM
  // group; prototype `rRailGroup`): a folder like a store's, with RomM's mark
  // and name (A opens and closes it), its flag (a spinner while connecting,
  // `!` for Can't reach and Sign-in expired, `off` for not connected), then
  // Installed (count), Emulators, and (2026-11-30, § Platforms and
  // Collections; prototype `tvromm_col.js`) **Platforms** with the platform
  // rows nested under it and **Collections** with yours, the PUBLIC caption
  // (not focusable) and other people's public ones. Focus on Platforms or
  // Collections shows its overview, except while its closed list holds the
  // open view; A opens or closes the list ("Close" / "Open"); Right goes into
  // the overview. Collections loading: a spinner; can't load: "!"; none: 0;
  // then no chevron and A goes in. Every fold is the list desktop and TV
  // mode share (`[ui] rail_closed`).
  import { drawnRommRows, type RommRailGroup, type RommRailKey, type RommRailRow } from '../../../../romm/rail';
  import { PUBLIC_CAPTION, ROMM_COLS_FOLD, ROMM_PLATFORMS_FOLD, SMART_MARK_TITLE } from '../../../../romm/collections';
  import TvRailRow from '../../../ui/TvRailRow.svelte';
  import TvIcon from '../../../ui/TvIcon.svelte';
  import TvRommMark from '../../../romm/TvRommMark.svelte';
  import { ROMM_FOLD_KEY, rommRowKey } from '../../../romm/tvRomm.svelte';
  import { toggleRailGroup, uiSettings } from '../../../../stores/uiSettings.svelte';
  import { railClosedCount } from '../../../../library/railFold';
  import { tvf } from '../../../focus/actions';
  import { railOpen } from '../../../nav.svelte';

  let { group, selected, onSelect }: { group: RommRailGroup; selected: RommRailKey | null; onSelect: (key: RommRailKey) => void } = $props();

  const tid = (testId: string) => testId.replace(/^library-rail-/, 'tv-lib-rail-');
  let open = $derived(!uiSettings.railGroupClosed('romm'));
  let count = $derived(railClosedCount('romm', group.rows.find((r) => r.kind === 'installed')?.count ?? null));
  let drawn = $derived(drawnRommRows(group.rows));
</script>

{#snippet foldRow(r: RommRailRow)}
  {@const canFold = typeof r.fold === 'object'}
  {@const isOpen = typeof r.fold === 'object' && r.fold.open}
  {@const held = r.held ?? null}
  <button
    class="ri sub tit-colrow"
    class:sel={selected === r.key || held !== null}
    class:holds={held !== null}
    data-k={rommRowKey(r.key)}
    data-al={canFold ? (isOpen ? 'Close' : 'Open') : 'Open'}
    data-rail-open
    data-holds-sel={held !== null ? '' : undefined}
    aria-expanded={canFold ? isOpen : undefined}
    aria-current={selected === r.key ? 'true' : undefined}
    data-testid={tid(r.testId)}
    use:tvf={{
      a: canFold ? () => toggleRailGroup(r.kind === 'platforms' ? ROMM_PLATFORMS_FOLD : ROMM_COLS_FOLD) : railOpen,
      focus: () => {
        if (held === null) onSelect(r.key);
      },
    }}
  >
    <span class="chev" class:open={isOpen}>{#if canFold}<TvIcon name="chevronRight" px={14} />{/if}</span>{r.label}{#if held !== null}<span class="holds">· {held}</span>{/if}{#if r.countKind === 'loading'}<span class="n" data-testid={tid(r.countTestId ?? '')}><span class="sspin" aria-label="Loading"></span></span>{:else if r.countKind === 'attention'}<span class="n warn" data-testid={tid(r.countTestId ?? '')}>!</span>{:else if r.count !== null}<span class="n" data-testid={tid(r.countTestId ?? '')}>{r.count}</span>{/if}
  </button>
{/snippet}

<div class="rgrp" class:closed={!open} data-grp="romm">
<TvRailRow
  k={ROMM_FOLD_KEY}
  fold={open}
  holdsSel={!open && selected !== null}
  closedCount={count}
  testId="tv-lib-fold-romm"
  onToggle={() => toggleRailGroup('romm')}
  ><TvRommMark />RomM{#if group.flag}{#if group.flag.text === 'busy'}<span class="sflag rbusy" aria-label={group.flag.title} data-testid="tv-lib-romm-flag"><span class="sspin"></span></span>{:else}<span
        class="sflag"
        class:off={group.flag.text === 'off'}
        aria-label={group.flag.title}
        data-testid="tv-lib-romm-flag">{group.flag.text}</span
      >{/if}{/if}</TvRailRow
>
{#if open}
  {#each drawn as r (r.key)}
    {#if r.kind === 'platforms' || r.kind === 'collections'}
      {@render foldRow(r)}
    {:else if r.parent !== undefined}
      {#if r.separator}
        <!-- Not focusable: Down moves from the last of yours straight to the first public one. -->
        <div class="ri-empty trc-sep" class:first={!r.separator.line} role="separator" data-testid="tv-lib-romm-public-caption">{PUBLIC_CAPTION}</div>
      {/if}
      <button
        class="ri sub tit-colsub"
        class:sel={selected === r.key}
        data-k={rommRowKey(r.key)}
        data-al="Open"
        data-rail-open
        aria-current={selected === r.key ? 'true' : undefined}
        title={r.title ?? undefined}
        data-testid={tid(r.testId)}
        use:tvf={{ a: railOpen, focus: () => onSelect(r.key) }}
      >
        {r.label}{#if r.marks?.star}<span class="trc-mark star" aria-label="Favourites"><TvIcon name="star" px={14} /></span>{/if}{#if r.marks?.smart}<span
            class="trc-mark"
            aria-label={SMART_MARK_TITLE}><TvIcon name="funnel" px={15} /></span
          >{/if}{#if r.count !== null}<span class="n">{r.count}</span>{/if}
      </button>
    {:else}
      <TvRailRow k={rommRowKey(r.key)} sub selected={selected === r.key} count={r.count} testId={tid(r.testId)} onSelect={() => onSelect(r.key)}>{r.label}</TvRailRow>
    {/if}
  {/each}
{/if}
</div>
