<script lang="ts">
  // The Library tab (TV mode plan § P8; tvmode.js `TABS.library`,
  // `libRailHTML`, `libPaint`, `ONF.lib`; TVRommStorefront README § Library ›
  // RomM group): the filter rail (All games, Recent, Updates, a divider,
  // the Backup drives folder, items 176–184, 420, then the storefront groups
  // by name: Amazon Games, Epic Games, GOG, RomM, Steam) beside the header
  // and a windowed grid of large covers (185–195; drives 421–424). The RomM
  // group's rows show RomM › Installed or a platform (Discover is removed
  // for now, 2026-11-17, pending its rework). Moving through the rail filters
  // at once and clears the search; A or Right goes into the grid. Y searches
  // live, LT sorts, RT is select mode (items 439–453): on a drive Y installs
  // or removes the picked games, elsewhere it backs them up.
  import { api, type DriveGame, type InstalledGame } from '../../../api';
  import { visibleLibraryGames } from '../../../library';
  import { driveKeyOf, matchesRail, type RailKey } from '../../../library/rail';
  import { librarySelection, selectRail } from '../../../library/selection.svelte';
  import { sortLabel } from '../../../library/sort';
  import { driveGrid, driveSortLabel } from '../../../library/drive';
  import { drives } from '../../../stores/drives.svelte';
  import { installed, refresh as refreshInstalled } from '../../../stores/installed.svelte';
  import { session } from '../../../stores/session.svelte';
  import { installAllFromDrive, removeFromDrive } from '../../../backups/install';
  import { removedFromDriveConfirm } from './libraryHeader';
  import { updates } from '../../../stores/updates.svelte';
  import Glyph from '../../glyphs/Glyph.svelte';
  import { gameFromDrive, gameFromRow, liveInstall, type TvGame } from '../../games';
  import { downloads } from '../../../stores/downloads.svelte';
  import { openBackupPage } from '../../backupActions';
  import { confirmBox, openKeyboard, openList } from '../../overlays/overlays.svelte';
  import { pushToast } from '../../../stores/toasts.svelte';
  import { registerSelectGrid, select, selEnd, selKeep, selToggle, type SelGame } from '../../select.svelte';
  import TvSelBar from '../../ui/TvSelBar.svelte';
  import { useScreen } from '../../screen.svelte';
  import TvChip from '../../ui/TvChip.svelte';
  import TvGameCover from '../../ui/TvGameCover.svelte';
  import TvGrid from '../../ui/TvGrid.svelte';
  import TvRail from '../../ui/TvRail.svelte';
  import TvRailRow from '../../ui/TvRailRow.svelte';
  import { driveGamesCache, lib, selectLibCols, selectLibRail, selectLibStore } from './library.svelte';
  import { setItchShowUnowned, toggleRailGroup, uiSettings } from '../../../stores/uiSettings.svelte';
  import { railClosedCount } from '../../../library/railFold';
  import type { DriveStoreGame, StoreGame } from '../../../api';
  import { isStoreRow } from '../../../gameKey';
  import { liveJobFor } from '../../../gamestores/jobs';
  import { canBackup } from '../../../gamestores/marks';
  import { storeGameMatches } from '../../../gamestores/view';
  import { gameStores } from '../../../stores/gameStores.svelte';
  import TvStoreCover from '../../stores/TvStoreCover.svelte';
  import TvStoreRail from '../../stores/TvStoreRail.svelte';
  import TvStoreView from '../../stores/TvStoreView.svelte';
  import { openStoreGame, playStore, quickStore, restoreFromDrive } from '../../stores/storeActions';
  import { driveStoreCache, tvStores } from '../../stores/storeState.svelte';
  import { mixedStoreGames, storeGameFromDrive } from '../../stores/libraryStores';
  import { tvDriveQuick, tvQuick } from '../../stores/storeWords';
  import { driveChips, driveCountLine, driveEmptyState, driveSortItems, emptyState, libraryGrid, countLine, searching, SEARCH_TITLE, SORT_TITLE, TV_SORTS, type EmptyState } from './libraryHeader';
  import { FOLDER_LABELS, folderKey, folderOf, libraryRail, NO_DRIVES, railEntry, railRowKey, type FolderId } from './libraryRail';
  import { tick, untrack } from 'svelte';
  import { isRommRailKey, rommRailGroup, rommSelectionFallback, type RommRailKey } from '../../../romm/rail';
  import { romm } from '../../../stores/romm.svelte';
  import { nav, scope, setFocus } from '../../nav.svelte';
  import { INSTALLED_SEARCH_TITLE } from '../../romm/rommTv';
  import { ROMM_FOLD_KEY, rommCatalog, rommRowKey, selectRommView, tvRomm } from '../../romm/tvRomm.svelte';
  import TvRommInstalled from './romm/TvRommInstalled.svelte';
  import TvRommPlatform from './romm/TvRommPlatform.svelte';
  import TvRommRail from './romm/TvRommRail.svelte';
  import TvRommEmulators from './romm/TvRommEmulators.svelte';
  import { emulatorsPlatform, TV_SEARCH_TITLE as EMULATORS_SEARCH_TITLE } from '../../../romm/emulators';
  import { ensureEmulators, resetEmulators, rommEmulators } from '../../../romm/emulators.svelte';
  import { searchTitle } from './romm/platformHeader';
  import {
    colGameMatches,
    ITCH_COLS_FOLD,
    ITCH_UNOWNED_TV,
    itchColControls,
    itchColsFallback,
    itchColsRail,
    itchColView,
  } from '../../../gamestores/itchCollections';
  import { ensureItchCollections, itchCols } from '../../../stores/itchCollections.svelte';
  import TvItchCollections from '../../stores/TvItchCollections.svelte';
  import TvStoreCollections from '../../stores/TvStoreCollections.svelte';
  import {
    colSearchable,
    COLS_SOURCES,
    findStoreCollection,
    storeColsFallback,
    storeColsFold,
    storeColsRail,
    storeColView,
    type StoreColsRail,
  } from '../../../gamestores/storeCollections';
  import { followStoreCollections, storeCols } from '../../../stores/storeCollections.svelte';
  import TvRommOverview from './romm/TvRommOverview.svelte';
  import TvRommCollection from './romm/TvRommCollection.svelte';
  import { colSearchTitle, colGamesShown, findCollection, rommColId, parseRommColKey, ROMM_COLS_FOLD, ROMM_PLATFORMS_FOLD } from '../../../romm/collections';
  import { followRommCollections, rommCols } from '../../../stores/rommCollections.svelte';
  import { setCollectionsView } from '../../../stores/collectionsView';
  import { rommHost } from '../../../romm/words';

  // "Now" once per rail recompute, as the desktop's Library reads it.
  let nowSeconds = $derived.by(() => {
    void installed.list;
    void updates.rows;
    return Math.floor(Date.now() / 1000);
  });
  let updateIds = $derived(new Set(updates.rows.map((r) => r.rom_id)));
  let rail = $derived(libraryRail(installed.list, updateIds, nowSeconds, drives.withPack));
  let selected = $derived(railEntry(rail, librarySelection.key));
  /** A store's Installed or Available on show (game stores), else null. */
  let storeView = $derived(tvStores.view);
  /** itch.io's Collections or a collection on show (TVItchStore README § Collections), else null. */
  let colsView = $derived(tvStores.cols);
  /** Steam's or GOG's Collections or a collection on show (TVStores README § Collections: Steam and GOG), else null. */
  let scView = $derived(tvStores.storeCols);
  /** Any store row is on show: a store's list or a store's collections. */
  let storeAny = $derived(storeView !== null || tvStores.colsKey !== null);

  // ---- Steam and GOG › Collections: the row and its collections while the
  // store can list your games; each store's load once its row can show.
  $effect(() => {
    for (const source of COLS_SOURCES) {
      const st = gameStores.status(source);
      void st?.connection;
      void st?.owned;
      void st?.steam?.key;
      void st?.tool.state;
      untrack(() => followStoreCollections(source));
    }
  });
  const storeGameOf = (key: string) => gameStores.game(key);
  let storeColRails = $derived(
    new Map<string, StoreColsRail>(
      COLS_SOURCES.flatMap((source) => {
        const r = storeColsRail(
          source,
          gameStores.status(source),
          storeCols.state(source),
          !uiSettings.railGroupClosed(storeColsFold(source)),
          tvStores.colsKey ?? '',
          storeGameOf,
        );
        return r ? [[source, r] as [string, StoreColsRail]] : [];
      }),
    ),
  );
  /** The open Steam or GOG collection's grid, for Y (it works only where it lists games). */
  let scGrid = $derived.by(() => {
    const v = scView;
    if (v?.kind !== 'one') return null;
    const c = findStoreCollection(storeCols.state(v.source), v.id);
    return c ? storeColView(c, storeGameOf, lib.query) : null;
  });
  // A Steam or GOG collection that can't show falls back to Collections; the store unable to list games, to its Installed.
  $effect(() => {
    const v = scView;
    const key = tvStores.colsKey;
    if (v === null || key === null || !gameStores.loaded) return;
    const to = storeColsFallback(key, gameStores.status(v.source), storeCols.state(v.source));
    if (to === key) return;
    untrack(() => {
      if (to === `store:${v.source}:installed`) selectLibStore(v.source, 'installed');
      else selectLibCols(to);
    });
  });

  // ---- itch.io › Collections: the row and its collections while itch.io is
  // connected; they load once itch.io shows connected.
  let itchStatus = $derived(gameStores.status('itch'));
  $effect(() => {
    void itchStatus?.connection;
    void itchStatus?.itch?.signed_in_with;
    untrack(() => ensureItchCollections());
  });
  let showUnowned = $derived(uiSettings.itchShowUnowned);
  let colsRail = $derived(itchColsRail(itchStatus, itchCols.state, showUnowned, !uiSettings.railGroupClosed(ITCH_COLS_FOLD), tvStores.colsKey ?? ''));
  /** The open collection's grid, for LT and Y (they work only where it lists games). */
  let colGrid = $derived.by(() => {
    const v = colsView;
    if (v?.kind !== 'one') return null;
    const c = itchCols.state.collections.find((x) => x.id === v.id);
    return c ? itchColView(c, itchCols.games(c.id), showUnowned, (g) => colGameMatches(g, lib.query)) : null;
  });
  let colControls = $derived(itchColControls(colGrid));
  // A collection that can't show falls back to Collections; itch.io gone, to its Installed.
  $effect(() => {
    const key = tvStores.colsKey;
    if (key === null || !gameStores.loaded) return;
    const to = itchColsFallback(key, itchStatus, itchCols.state);
    if (to === key) return;
    untrack(() => {
      if (to === 'store:itch:installed') selectLibStore('itch', 'installed');
      else selectLibCols(to);
    });
  });

  /** LT in a collection: shows or hides games you don't own, with its card. */
  function toggleUnowned() {
    const on = !uiSettings.itchShowUnowned;
    setItchShowUnowned(on);
    pushToast(ITCH_UNOWNED_TV.card(on), 'success');
  }

  // ---- RomM (TVRommStorefront README § Library › RomM group). The catalog
  // of the server GRID knows; its platforms while RomM is connected.
  const catalog = rommCatalog();
  let rommConnected = $derived(romm.status.connection === 'connected');
  $effect(() => {
    if (!rommConnected) return;
    catalog.loadPlatforms().catch(() => {});
    void catalog.loadLaunchDefaults();
  });
  $effect(() => (rommConnected ? catalog.watch() : undefined));
  // RomM › Emulators: the list loads once the platforms show an Emulators
  // platform (the rail row's count and its view).
  let hasEmulators = $derived(rommConnected && emulatorsPlatform(catalog.platforms) !== null);
  $effect(() => {
    const server = romm.status.server_url;
    const on = hasEmulators;
    untrack(() => {
      if (on) ensureEmulators(server);
      else if (!rommConnected) resetEmulators();
    });
  });
  // RomM › Collections: the list loads whenever RomM connects, as the platforms do.
  $effect(() => {
    const on = rommConnected;
    const server = romm.status.server_url;
    untrack(() => followRommCollections(on, server));
  });
  // The collections view on show (if any): its games load now, and only its.
  $effect(() => {
    const key = tvStores.colsKey ?? (storeAny ? null : tvRomm.view);
    untrack(() => setCollectionsView(key));
    return () => untrack(() => setCollectionsView(null));
  });
  let rommGroup = $derived(
    rommRailGroup(romm.status, rommConnected ? catalog.platforms : null, installed.list, rommEmulators.load, {
      collections: rommCols.state,
      platformsOpen: !uiSettings.railGroupClosed(ROMM_PLATFORMS_FOLD),
      collectionsOpen: !uiSettings.railGroupClosed(ROMM_COLS_FOLD),
      selected: tvRomm.view ?? '',
    }),
  );
  /**
   * The RomM row on show, after the fallback: when RomM drops while Discover
   * or a platform is open, RomM › Installed; when the group goes, none (All
   * games). Derived, so the rail marks the row it falls back to in the same
   * redraw that removes the old one, and focus lands on it, never on a row by
   * its position (which would select that row).
   */
  let rommKey = $derived.by((): RommRailKey | null => {
    const v = tvRomm.view;
    if (v === null || storeAny) return null;
    const to = rommSelectionFallback(v, rommGroup);
    return to === 'all' ? null : (to as RommRailKey);
  });
  let rommRow = $derived(rommKey === null || rommGroup === null ? null : (rommGroup.rows.find((r) => r.key === rommKey) ?? null));
  /** Library › RomM › Platforms or Collections (the overviews), or a collection. */
  let rommOverview = $derived(rommRow?.kind === 'platforms' || rommRow?.kind === 'collections' ? rommRow.kind : null);
  let rommCollection = $derived.by(() => {
    const v = rommRow?.kind === 'collection' ? parseRommColKey(rommRow.key) : null;
    return v?.kind === 'one' ? findCollection(rommCols.state, v.id) : null;
  });
  /** The open collection lists games: Y and RT work (not while it loads, failed or is empty). */
  let rommColGames = $derived.by(() => {
    const c = rommCollection;
    if (c === null) return false;
    const g = rommCols.state.games[rommColId(c)];
    return g?.phase === 'ok' && colGamesShown(g.games ?? [], catalog.platforms).shown.length > 0;
  });
  /** RomM › Emulators on show: rows, not covers; Y searches only once its list is here. */
  let emulatorsView = $derived(rommRow?.kind === 'emulators');
  let emulatorsReady = $derived(rommEmulators.load?.phase === 'ready');

  // The fallback written back, with focus on the row now selected.
  $effect(() => {
    const v = tvRomm.view;
    const to = rommKey;
    if (v === null || storeAny || v === to) return;
    if (to === null) selectLibRail('all');
    else selectRommView(to);
    void tick().then(() => {
      if (nav.tab !== 'library' || nav.pages.length > 0 || nav.layers.length > 0) return;
      const root = scope();
      // A closed RomM stays closed (the fallback never opens a folder): its
      // heading, which holds the selection, takes the focus.
      const k = to === null ? railRowKey('all') : uiSettings.railGroupClosed('romm') ? ROMM_FOLD_KEY : rommRowKey(to);
      const el = root?.querySelector<HTMLElement>(`[data-k="${k}"]`) ?? null;
      if (el) setFocus(el, { instant: true });
    });
  });

  // A row that went away (an unplugged drive, a platform's last game
  // uninstalled) falls back to All games, written back to the store.
  // A RomM row the desktop selected (the selection is shared for the
  // session) shows as the RomM view here.
  $effect(() => {
    const key = librarySelection.key;
    if (isRommRailKey(key)) {
      if (tvRomm.view === null && !storeAny) selectRommView(key);
      return;
    }
    if (selected.key !== key) {
      // The drive went away (item 452): select mode ends with it.
      selEnd();
      selectRail(selected.key);
      lib.query = '';
    }
  });

  // The registry again each time the tab shows: Recent and Recently played
  // read `last_played_at`, which a launch stamps with no event.
  $effect(() => {
    refreshInstalled().catch(() => {});
  });

  let driveKey = $derived(driveKeyOf(selected.key));
  let drive = $derived(driveKey === null ? null : drives.byKey(driveKey));
  let driveGames = $state.raw<DriveGame[] | null>(null);
  let driveGamesFor = $state<string | null>(null);

  // The drive's games, again whenever its pack changes or the registry does
  // (a finished install flips a cover to Play). Kept per drive for the
  // session, so coming back from Details draws the grid at once.
  $effect(() => {
    const key = driveKey;
    void drive?.pack?.updated;
    void drive?.pack?.game_count;
    void installed.list;
    if (key === null) return;
    const cached = driveGamesCache.get(key);
    if (driveGamesFor !== key) {
      driveGames = cached ?? null;
      driveGamesFor = key;
    }
    let cancelled = false;
    api
      .driveGames(key)
      .then((games) => {
        if (cancelled) return;
        driveGamesCache.set(key, games);
        driveGames = games;
        driveGamesFor = key;
      })
      .catch(() => {
        // The grid keeps what it had; an unreadable pack has no rail row.
      });
    return () => {
      cancelled = true;
    };
  });

  function rowFor(g: DriveGame): InstalledGame | null {
    return installed.list.find((r) => r.rom_id === g.rom_id) ?? null;
  }

  /** All games, Recent and Updates mix platforms: their covers carry tags (item 186). */
  let mixed = $derived(selected.key === 'all' || selected.key === 'recent' || selected.key === 'updates');

  /** The selected row's covers under a search (`''`: the row's whole list). */
  function gridFor(query: string): TvGame[] {
    if (driveKey !== null) {
      const list = driveGamesFor === driveKey && driveGames ? driveGames : [];
      return driveGrid(list, query, lib.driveSort).map((g) => gameFromDrive(driveKey!, g, rowFor(g), updateIds));
    }
    // Store games have their own covers (game stores): the RomM grid leaves their rows out.
    const rows = visibleLibraryGames(installed.list).filter((r) => !isStoreRow(r) && matchesRail(r, selected.key, updateIds, nowSeconds));
    return libraryGrid(rows, query, lib.sort).map((r) => gameFromRow(r, updateIds));
  }
  let games = $derived(gridFor(lib.query));
  /** The row's whole list, for select mode: picks a search hides are kept. */
  let allGames = $derived(lib.query.trim() === '' ? games : gridFor(''));
  let driveLoading = $derived(driveKey !== null && drive !== null && (driveGamesFor !== driveKey || driveGames === null));

  // ---- Game stores in the Library's own rows (TVStores README § Library):
  // All games, Recent and Updates hold the installed store games too, with
  // the store's tag; a drive's grid holds its GOG games after its RomM ones.
  let storeExtra = $derived.by((): StoreGame[] => {
    if (storeAny || driveKey !== null) return [];
    if (selected.key !== 'all' && selected.key !== 'recent' && selected.key !== 'updates') return [];
    return mixedStoreGames(gameStores.installedGames, installed.list, selected.key, nowSeconds).filter((g) => storeGameMatches(g, lib.query));
  });
  // Each drive's GOG games, read again when its pack changes or a restore
  // or a backup ends.
  let driveStore = $state<Record<string, DriveStoreGame[]>>({});
  $effect(() => {
    void tvStores.driveVersion;
    void installed.list;
    const keys = drives.withPack.map((d) => `${d.key}\u0000${d.pack?.updated ?? ''}`);
    let cancelled = false;
    for (const k of keys) {
      const key = k.split('\u0000')[0];
      const cached = driveStoreCache.get(key);
      if (cached) driveStore[key] = cached;
      api
        .driveStoreGames(key)
        .then((list) => {
          if (cancelled) return;
          driveStoreCache.set(key, list);
          driveStore[key] = list;
        })
        .catch(() => {});
    }
    return () => {
      cancelled = true;
    };
  });
  let driveGog = $derived(
    driveKey === null ? [] : (driveStore[driveKey] ?? []).filter((g) => lib.query.trim() === '' || g.name.toLowerCase().includes(lib.query.trim().toLowerCase())),
  );
  type Item = { kind: 'romm'; g: TvGame } | { kind: 'store'; g: StoreGame } | { kind: 'drive'; g: DriveStoreGame };
  let items = $derived<Item[]>([
    ...games.map((g) => ({ kind: 'romm' as const, g })),
    ...storeExtra.map((g) => ({ kind: 'store' as const, g })),
    ...driveGog.map((g) => ({ kind: 'drive' as const, g })),
  ]);
  const itemKey = (it: Item) => (it.kind === 'romm' ? coverKey(it.g) : it.kind === 'store' ? `ls${it.g.key}` : `dsg${it.g.key}`);
  const itemCover = (it: Item) => (it.kind === 'romm' ? it.g.cover : it.g.cover || null);
  /** A drive's GOG game as a store game: the owned library's, else the drive's record. */
  const driveStoreGame = (dg: DriveStoreGame): StoreGame => gameStores.game(dg.key) ?? storeGameFromDrive(dg);
  /** A drive row's count includes its GOG games. */
  const rowCount = (key: RailKey, n: number) => {
    const d = driveKeyOf(key);
    return d === null ? n : n + (driveStore[d]?.length ?? 0);
  };

  let empty = $derived.by((): EmptyState | null => {
    if (items.length > 0 || driveLoading) return null;
    if (driveKey !== null) return driveEmptyState(selected.label, drive !== null, lib.query);
    return emptyState(selected.key, lib.query);
  });
  let chips = $derived(drive ? driveChips(drive) : null);

  // ---- Select mode (items 439–453).
  const selGame = (g: TvGame): SelGame => ({ id: g.id, size: g.drive ? g.drive.game.size : (g.row?.filesize_bytes ?? 0) });
  let selGames = $derived<SelGame[]>(games.map(selGame));
  let selAllGames = $derived<SelGame[]>(allGames.map(selGame));
  // A pick the row no longer lists goes; a search that hides one keeps it
  // (the bar counts and sizes it, Y acts on it).
  $effect(() => {
    // A store view and a RomM view keep their own picks.
    if (select.on && !storeAny && !rommKey) selKeep(selAllGames.map((g) => g.id));
  });

  function pickedGames(ids: readonly string[]): TvGame[] {
    return allGames.filter((g) => ids.includes(g.id));
  }

  /** Y on a drive: "<n> games on <pack>" with Install and Remove (items 449–451). */
  function driveAct(ids: string[]) {
    if (driveKey === null || drive === null) return;
    const key = driveKey;
    const pack = drive.pack?.name ?? drive.label;
    const label = drive.label;
    const picked = pickedGames(ids).flatMap((g) => (g.drive ? [{ game: g.drive.game, installed: g.installed }] : []));
    const n = picked.length;
    const word = (k: number) => `${k} game${k === 1 ? '' : 's'}`;
    void openList({
      title: `${word(n)} on ${pack}`,
      items: [
        {
          label: `Install ${word(n)}`,
          testId: 'tv-drive-install-all',
          onPick: () => {
            const todo = picked.filter((p) => !p.installed && liveInstall(downloads.entries, p.game.rom_id) === null).map((p) => p.game);
            selEnd();
            void installAllFromDrive(key, todo, { label });
          },
        },
        {
          label: `Remove ${n} from drive…`,
          danger: true,
          testId: 'tv-drive-remove-all',
          onPick: () => {
            void confirmBox({
              ...removedFromDriveConfirm(n, pack),
              danger: true,
              onOk: () => {
                selEnd();
                removeFromDrive(key, pack, picked.map((p) => p.game)).catch((err: unknown) =>
                  pushToast(err instanceof Error ? err.message : String(err), 'error'),
                );
              },
            });
          },
        },
      ],
    });
  }

  /** Y elsewhere: the Backup page for the picked games (item 443). */
  function backupAct(ids: string[]) {
    const romIds = pickedGames(ids).flatMap((g) => (g.romId !== null ? [g.romId] : []));
    openBackupPage({ kind: 'games', count: romIds.length }, romIds);
  }

  $effect(() => {
    // A store view registers its own (GOG › Installed), a RomM view its own.
    if (storeAny || rommKey) return;
    return registerSelectGrid({
      games: () => selGames,
      all: () => selAllGames,
      drive: () => driveKey !== null,
      connected: () => session.connected,
      act: (ids) => (driveKey !== null ? driveAct(ids) : backupAct(ids)),
    });
  });

  function search() {
    const before = lib.query;
    void openKeyboard({
      title: SEARCH_TITLE,
      value: lib.query,
      onInput: (v) => (lib.query = v),
      onDone: (v) => (lib.query = v),
      // B: the field keeps the value it had (item 385).
      onCancel: () => (lib.query = before),
    });
  }

  function sortList() {
    if (driveKey !== null) {
      void openList({
        title: SORT_TITLE,
        items: driveSortItems(lib.driveSort).map((i) => ({ label: i.label, checked: i.checked, testId: `tv-drive-sort-${i.sort}`, onPick: () => (lib.driveSort = i.sort) })),
      });
      return;
    }
    void openList({
      title: SORT_TITLE,
      items: TV_SORTS.map((s) => ({ label: sortLabel(s), checked: lib.sort === s, testId: `tv-lib-sort-${s}`, onPick: () => (lib.sort = s) })),
    });
  }

  /** GOG › Installed: the one store view with select mode (user decision 2026-11-13). */
  const backupInstalled = () => !!tvStores.view && canBackup(tvStores.view.source) && tvStores.view.part === 'installed';

  /** Y on RomM › Installed or a platform: the grid narrows as you type. */
  function searchRomm(title: string) {
    const before = tvRomm.query;
    void openKeyboard({
      title,
      value: tvRomm.query,
      onInput: (v) => (tvRomm.query = v),
      onDone: (v) => (tvRomm.query = v),
      onCancel: () => (tvRomm.query = before),
    });
  }

  useScreen({
    // A store view has Y Search, and RT Select in GOG › Installed
    // (tvstores.js `TABS.library.hints`); no sort. RomM: Installed Y, LT
    // and RT, a platform Y and RT.
    hints: () => {
      // Steam's and GOG's: Y Search in a collection that lists games; the overview, none.
      if (scView) return colSearchable(scGrid) ? [{ button: 'Y', label: 'Search' }] : [];
      // A collection that lists games: Y Search and LT (games you don't own); the overview, none.
      if (colsView) return colControls ? [{ button: 'Y', label: 'Search' }, { button: 'LT', label: ITCH_UNOWNED_TV.hint(showUnowned) }] : [];
      if (tvStores.view) return backupInstalled() ? [{ button: 'Y', label: 'Search' }, { button: 'RT', label: 'Select' }] : [{ button: 'Y', label: 'Search' }];
      if (emulatorsView) return emulatorsReady ? [{ button: 'Y', label: 'Search' }] : [];
      // RomM's overviews: no Y, LT or RT; a collection: Y and RT while it lists games.
      if (rommOverview) return [];
      if (rommRow?.kind === 'collection') return rommColGames ? [{ button: 'Y', label: 'Search' }, { button: 'RT', label: 'Select' }] : [];
      if (rommKey !== null && rommKey !== 'romm:installed') return [{ button: 'Y', label: 'Search' }, { button: 'RT', label: 'Select' }];
      return [
        { button: 'Y', label: 'Search' },
        { button: 'LT', label: 'Sort' },
        { button: 'RT', label: 'Select' },
      ];
    },
    get y() {
      if (scView) return colSearchable(scGrid) ? search : undefined;
      if (colsView) return colControls ? search : undefined;
      if (rommKey === 'romm:installed') return () => searchRomm(INSTALLED_SEARCH_TITLE);
      if (emulatorsView) return emulatorsReady ? () => searchRomm(EMULATORS_SEARCH_TITLE) : undefined;
      if (rommOverview) return undefined;
      if (rommRow?.kind === 'collection') {
        const name = rommCollection?.name ?? '';
        return rommColGames ? () => searchRomm(colSearchTitle(name)) : undefined;
      }
      if (rommKey !== null) return () => searchRomm(searchTitle(rommRow?.label ?? ''));
      return search;
    },
    get lt() {
      if (scView) return undefined;
      if (colsView) return colControls ? toggleUnowned : undefined;
      if (rommKey !== null) return rommKey === 'romm:installed' && !emulatorsView ? sortList : undefined;
      return tvStores.view ? undefined : sortList;
    },
    get rt() {
      if (colsView || scView) return undefined;
      if (rommOverview || (rommRow?.kind === 'collection' && !rommColGames)) return undefined;
      if (rommKey !== null) return emulatorsView ? undefined : selToggle;
      return tvStores.view && !backupInstalled() ? undefined : selToggle;
    },
  });

  const tid = (testId: string) => testId.replace(/^library-rail-/, 'tv-lib-rail-');
  const holds = (id: FolderId) => !storeAny && !rommKey && uiSettings.railGroupClosed(id) && folderOf(selected.key) === id;
  let drivesOpen = $derived(!uiSettings.railGroupClosed('drives'));
  /** A desktop rail row is selected while no store or RomM view shows. */
  const ownSel = (key: string) => !storeAny && !rommKey && selected.key === key;
  const coverKey = (g: TvGame) => `${driveKey !== null ? 'dg' : 'lg'}${g.id}`;
  const emptyParts = (body: string) => body.split('(Y)');
</script>

{#snippet rommRail()}
  {#if rommGroup}<TvRommRail group={rommGroup} selected={rommKey} onSelect={selectRommView} />{/if}
{/snippet}

<div class="split" data-testid="tv-library">
  <TvRail label="Library" scroll="lib-rail">
    {#each rail.filters as e (e.key)}
      <TvRailRow k={railRowKey(e.key)} selected={ownSel(e.key)} count={e.count} testId={tid(e.testId)} onSelect={() => selectLibRail(e.key)}>{e.label}</TvRailRow>
    {/each}
    <hr />
    <div class="rgrp" class:closed={!drivesOpen} data-grp="drives">
      <TvRailRow
        k={folderKey('drives')}
        fold={drivesOpen}
        holdsSel={holds('drives')}
        closedCount={railClosedCount('drives', rail.drives.length)}
        testId="tv-lib-fold-drives"
        onToggle={() => toggleRailGroup('drives')}>{FOLDER_LABELS.drives}</TvRailRow
      >
      {#if drivesOpen}
        {#each rail.drives as e (e.key)}
          <TvRailRow k={railRowKey(e.key)} sub selected={ownSel(e.key)} count={rowCount(e.key, e.count)} testId={tid(e.testId)} onSelect={() => selectLibRail(e.key)}>{e.label}</TvRailRow>
        {:else}
          <div class="ri-empty" data-testid="tv-lib-no-drives">{NO_DRIVES}</div>
        {/each}
      {/if}
    </div>
    <TvStoreRail onSelect={selectLibStore} romm={rommGroup ? rommRail : undefined} cols={colsRail} storeCols={storeColRails} onSelectCols={selectLibCols} />
  </TvRail>
  <div class="main">
    {#if rommKey === 'romm:installed'}
      <TvRommInstalled />
    {:else if rommKey !== null && rommRow && rommRow.kind === 'emulators'}
      <TvRommEmulators />
    {:else if rommKey !== null && rommOverview}
      {#key rommOverview}
        <TvRommOverview mode={rommOverview} {catalog} platformRows={(rommGroup?.rows ?? []).filter((r) => r.parent === 'platforms')} host={rommHost(romm.status)} />
      {/key}
    {:else if rommKey !== null && rommRow?.kind === 'collection'}
      {#if rommCollection}
        {#key rommKey}
          <TvRommCollection {catalog} collection={rommCollection} host={rommHost(romm.status)} />
        {/key}
      {/if}
    {:else if rommKey !== null && rommRow}
      {#key rommKey}
        <TvRommPlatform {catalog} row={rommRow} />
      {/key}
    {:else if scView}
      {#key tvStores.colsKey}
        <TvStoreCollections view={scView} query={lib.query} />
      {/key}
    {:else if colsView}
      {#key tvStores.colsKey}
        <TvItchCollections view={colsView} query={lib.query} />
      {/key}
    {:else if storeView}
      {#key `${storeView.source}:${storeView.part}`}
        <TvStoreView source={storeView.source} part={storeView.part} query={lib.query} />
      {/key}
    {:else}
    {#if driveKey !== null}
      <div class="vh" id="lib-h" data-testid="tv-lib-header">
        <h1 data-testid="tv-lib-name">{selected.label}</h1>
        {#if drive}<span class="cnt" data-testid="tv-lib-count">{driveCountLine(drive, [...games.map((g) => g.drive!.game), ...driveGog])}</span>{/if}
        {#if chips}
          <TvChip testId="tv-lib-emus">Emulators: <b>{chips.emulators}</b></TvChip>
          <TvChip testId="tv-lib-fw">Firmware: <b>{chips.firmware}</b></TvChip>
        {/if}
        {#if (driveStore[driveKey] ?? []).length > 0}
          {@const n = (driveStore[driveKey] ?? []).length}
          <TvChip testId="tv-lib-gog">GOG: <b>{n} game{n === 1 ? '' : 's'}</b></TvChip>
        {/if}
        <span class="sp"></span>
        <TvChip glyph="RT">Select</TvChip>
        <TvChip glyph="LT" testId="tv-lib-sort">Sort: <b>{driveSortLabel(lib.driveSort)}</b></TvChip>
      </div>
    {:else}
      <div class="vh" id="lib-h" data-testid="tv-lib-header">
        <h1 data-testid="tv-lib-name">{selected.label}</h1>
        <span class="cnt" data-testid="tv-lib-count">{countLine(items.length)}</span>
        {#if searching(lib.query)}<TvChip testId="tv-lib-search">Search: <b>{lib.query}</b></TvChip>{/if}
        <span class="sp"></span>
        <TvChip glyph="RT">Select</TvChip>
        <TvChip glyph="LT" testId="tv-lib-sort">Sort: <b>{sortLabel(lib.sort)}</b></TvChip>
        <TvChip glyph="Y">Search</TvChip>
      </div>
    {/if}
    <TvGrid id="lib-grid" scroll="lib-grid" {items} key={itemKey} cover={itemCover} listKey={selected.key} testId="tv-lib-grid">
      {#snippet cell(it)}
        {#if it.kind === 'romm'}
          <TvGameCover k={coverKey(it.g)} game={it.g} plat={mixed || driveKey !== null} selectable testId={`tv-cover-${coverKey(it.g)}`} />
        {:else if it.kind === 'store'}
          {@const sg = it.g}
          {@const j = liveJobFor(downloads.entries, sg.key)}
          {@const q = tvQuick(sg, gameStores.status(sg.source), j)}
          <TvStoreCover k={itemKey(it)} game={sg} job={j} quick={q} mixed testId={`tv-cover-ls-${sg.store_id}`} onA={() => openStoreGame(sg.key, sg.title)} onX={() => quickStore(sg, q)} />
        {:else}
          {@const dg = it.g}
          {@const sg = driveStoreGame(dg)}
          {@const j = liveJobFor(downloads.entries, dg.key)}
          {@const here = gameStores.game(dg.key)?.installed ?? false}
          {@const q = tvDriveQuick(here, j)}
          <TvStoreCover
            k={itemKey(it)}
            game={{ ...sg, installed: here }}
            job={j}
            quick={q}
            mixed
            testId={`tv-cover-dsg-${sg.store_id}`}
            onA={() => drive && openStoreGame(dg.key, dg.name, { key: drive.key, name: drive.pack?.name ?? drive.label })}
            onX={() => {
              if (q === 'Play') void playStore(sg);
              else if (q && drive) void restoreFromDrive(drive.key, dg.key);
            }}
          />
        {/if}
      {/snippet}
      {#if empty}
        <div class="empty" data-testid="tv-lib-empty">
          <h2>{empty.title}</h2>
          {#each emptyParts(empty.body) as part, i (i)}{#if i > 0}<Glyph button="Y" />{/if}{part}{/each}
        </div>
      {/if}
    </TvGrid>
    <TvSelBar games={selGames} all={selAllGames} drive={driveKey !== null} />
    {/if}
  </div>
</div>
