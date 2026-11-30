<script lang="ts">
  // Library › RomM › a collection in TV mode (TVRommStorefront README §
  // Library › RomM › Platforms and Collections › A collection; prototype
  // `trcPaint`): "Top rated · RomM collection" (Favourites: a star), "5 games
  // · 4 installed · by admin" ("2 of 5 games match" while searching), the
  // description line (handmade), the chips Smart · <rule>, Public (your own
  // public one), No default emulator: <system> (A opens its System page, or
  // Settings › Systems), N not shown, the search, the header buttons Backup
  // all N… and Refresh, and RT Select / Y Search. Then RomM's covers with
  // platform tags, as a platform's (A Details, X Play / Install), or a panel:
  // loading, can't load (Retry), empty, a smart one with no games, no match.
  // Y and RT are the Library tab's and work only while it lists games.
  import { colGamesShown, colChips, colCountLine, colDescription, colHasGames, colLoading, colNoEmulator, colNoMatch, colPanel, colRefresh, colView, COL_SUB, noEmulatorChip, rommColId, type RommColAct } from '../../../../romm/collections';
  import { platformGames, type RommGridItem } from '../../../../romm/platformGames';
  import { rommInstalledRows } from '../../../../romm/rail';
  import type { RommCollection } from '../../../../api';
  import type { Catalog } from '../../../../server/catalog.svelte';
  import { installed } from '../../../../stores/installed.svelte';
  import { navigation } from '../../../../stores/navigation.svelte';
  import { romm } from '../../../../stores/romm.svelte';
  import { ensureRommCollection, refreshRommCollection, rommCols } from '../../../../stores/rommCollections.svelte';
  import { session } from '../../../../stores/session.svelte';
  import { updates } from '../../../../stores/updates.svelte';
  import { openBackupPage } from '../../../backupActions';
  import { openSystem } from '../../../gameActions';
  import { gameFromSummary, type TvGame } from '../../../games';
  import Glyph from '../../../glyphs/Glyph.svelte';
  import TvRommMark from '../../../romm/TvRommMark.svelte';
  import { tvRomm } from '../../../romm/tvRomm.svelte';
  import { registerSelectGrid, select, selKeep, type SelGame } from '../../../select.svelte';
  import { tvSystems } from '../../../systemsTv.svelte';
  import TvButton from '../../../ui/TvButton.svelte';
  import TvChip from '../../../ui/TvChip.svelte';
  import TvGameCover from '../../../ui/TvGameCover.svelte';
  import TvGrid from '../../../ui/TvGrid.svelte';
  import TvIcon from '../../../ui/TvIcon.svelte';
  import TvSelBar from '../../../ui/TvSelBar.svelte';
  import { backupAllLabel, matchesTitle, searching } from './platformHeader';

  let { catalog, collection, host }: { catalog: Catalog; collection: RommCollection; host: string } = $props();

  let id = $derived(rommColId(collection));
  $effect(() => ensureRommCollection(id));

  let st = $derived(rommCols.state);
  let split = $derived(colGamesShown(st.games[id]?.games ?? [], catalog.platforms));
  let merged = $derived(platformGames(split.shown, rommInstalledRows(installed.list), romm.status.server_url).filter((i) => i.kind === 'server'));
  let q = $derived(tvRomm.query);
  let grid = $derived(colView(st, collection, merged, split.hidden, (i) => i.kind === 'server' && matchesTitle(i.game.name, q)));
  let panel = $derived(colPanel(grid, 'tv', host));
  let chips = $derived(colChips(grid, host));
  let noEmu = $derived(grid.state === 'loading' || grid.state === 'fail' ? [] : colNoEmulator(split.shown, catalog.platforms, catalog.defaultEmulators));
  let description = $derived(colDescription(grid));
  let updateIds = $derived(new Set(updates.rows.map((r) => r.rom_id)));
  let listed = $derived(colHasGames(grid));

  type Cell = { item: RommGridItem; game: TvGame };
  const cellOf = (item: RommGridItem): Cell | null => {
    if (item.kind !== 'server') return null;
    const p = catalog.platformOf(item.game);
    return { item, game: gameFromSummary(item.game, catalog.labelFor(item.game), p?.slug ?? '', item.installed, updateIds) };
  };
  let all = $derived(grid.all.flatMap((i) => cellOf(i) ?? []));
  let shown = $derived(grid.shown.flatMap((i) => cellOf(i) ?? []));

  function act(a: RommColAct) {
    if (a === 'refresh' || a === 'retry') void refreshRommCollection(id);
  }

  /** The chip: that system's page, or Settings › Systems for a system GRID has no page for. */
  function openNoEmu() {
    const system = noEmu[0];
    if (tvSystems.rows.some((r) => r.key === system || r.name === system)) openSystem(system);
    else navigation.goSettings('systems');
  }

  const romIds = (cells: readonly Cell[]) => cells.flatMap((c) => (c.game.romId !== null ? [c.game.romId] : []));
  const platformIds = (cells: readonly Cell[]) => [...new Set(cells.flatMap((c) => (c.item.kind === 'server' ? [c.item.game.platform_id] : [])))];

  /** Backup all N…: every game the collection shows ("Backup Top rated · 5 games"). */
  function backupAll() {
    if (all.length === 0) return;
    openBackupPage({ kind: 'platform', platform: collection.name, count: all.length }, romIds(all), platformIds(all));
  }

  // ---- Select mode: Y backs the picked games up. A search that hides a pick keeps it.
  const selGame = (c: Cell): SelGame => ({ id: c.game.id, size: c.item.kind === 'server' ? c.item.game.fs_size_bytes : 0 });
  let selGames = $derived<SelGame[]>(shown.map(selGame));
  let selAllGames = $derived<SelGame[]>(all.map(selGame));
  $effect(() => {
    if (select.on) selKeep(selAllGames.map((g) => g.id));
  });
  $effect(() =>
    registerSelectGrid({
      games: () => selGames,
      all: () => selAllGames,
      drive: () => false,
      connected: () => session.connected,
      act: (ids) => {
        const picked = all.filter((c) => ids.includes(c.game.id));
        openBackupPage({ kind: 'games', count: picked.length }, romIds(picked), platformIds(picked));
      },
    }),
  );
</script>

<div class="vh two" id="lib-h" data-testid="tv-romm-collection-header">
  <div class="vh-top">
    <h1 data-testid="tv-lib-name">
      {collection.name}{#if collection.is_favorite}<span class="trc-mark star"><TvIcon name="star" px={20} /></span>{/if}
      <span class="muted">· {COL_SUB}</span>
    </h1>
    <span class="cnt" data-testid="tv-lib-count">{colCountLine(grid, listed && searching(q))}</span>
  </div>
  {#if description}<p class="trc-desc" data-testid="tv-romm-collection-description">{description}</p>{/if}
  <div class="vh-row" data-nav="h">
    {#if chips.smart}<TvChip testId="tv-romm-collection-smart"><TvIcon name="funnel" px={15} />Smart · <b>{chips.smart.rule}</b></TvChip>{/if}
    {#if chips.public}<TvChip testId="tv-romm-collection-public">Public</TvChip>{/if}
    {#if noEmu.length > 0}
      <TvChip k="ch-emu" warn al="Open in Systems" testId="tv-romm-collection-noemu" onA={openNoEmu}>{noEmulatorChip(noEmu)}</TvChip>
    {/if}
    {#if chips.hidden}<TvChip testId="tv-romm-collection-hidden">{chips.hidden.text}</TvChip>{/if}
    {#if listed && searching(q)}<TvChip testId="tv-lib-search">Search: <b>{q.trim()}</b></TvChip>{/if}
    <span class="sp"></span>
    {#if listed}
      <TvButton k="bk-all" al="Backup" testId="tv-romm-collection-backup-all" onA={backupAll}>{backupAllLabel(all.length)}</TvButton>
    {/if}
    {#if colRefresh(grid)}<TvButton k="tch-ref" al="Refresh" testId="tv-romm-collection-refresh" onA={() => act('refresh')}>Refresh</TvButton>{/if}
    {#if listed}
      <TvChip glyph="RT">Select</TvChip>
      <TvChip glyph="Y">Search</TvChip>
    {/if}
  </div>
</div>

{#if grid.state === 'loading'}
  <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-romm-collection-loading">
    <div class="sload" style="grid-column:1/-1">
      <p class="note"><span class="sspin"></span> {colLoading(collection.name)}</p>
      <div class="sskel"><i></i><i></i><i></i><i></i><i></i></div>
    </div>
  </TvGrid>
{:else if panel}
  <TvGrid id="lib-grid" scroll="lib-grid" testId="tv-romm-collection-panel">
    <div class="sstate" class:err={panel.tone === 'err'} data-testid={`tv-${panel.testId}`}>
      <TvRommMark lg />
      <h2>{panel.title}</h2>
      <p>{panel.body}</p>
      <div class="btns" data-nav="h">
        {#each panel.actions as a (a.act)}
          <TvButton k={`tcb-${a.act}`} primary={a.primary} testId={`tv-romm-collection-${a.act}`} onA={() => act(a.act)}>{a.label}</TvButton>
        {/each}
      </div>
    </div>
  </TvGrid>
{:else}
  <TvGrid id="lib-grid" scroll="lib-grid" items={shown} key={(c) => `cg${c.game.id}`} cover={(c) => c.game.cover} listKey={`romm-col:${id}`} testId="tv-lib-grid">
    {#snippet cell(c)}
      <TvGameCover k={`cg${c.game.id}`} game={c.game} plat selectable testId={`tv-cover-cg${c.game.id}`} />
    {/snippet}
    {#if grid.state === 'nomatch'}
      <div class="empty" data-testid="tv-lib-empty">
        <h2>{colNoMatch(collection.name, q)}</h2>
        Press <Glyph button="Y" /> to change the search.
      </div>
    {/if}
  </TvGrid>
  <TvSelBar games={selGames} all={selAllGames} />
{/if}
