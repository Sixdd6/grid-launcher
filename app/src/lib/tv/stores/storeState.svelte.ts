// TV mode's store state that outlives a screen (TvStage remounts a tab on
// every switch): which store view the Library shows, the cloud
// syncs running, and each drive's GOG games as last read. The stores' own
// data is the shared `gameStores` store (E1). The store folders' open or
// closed is the one list desktop and TV mode share (`[ui] rail_closed`).
import type { DriveStoreGame, StoreSource } from '../../api';
import { parseStoreRailKey, storeRailKey, type StorePart, type StoreRailKey } from '../../gamestores/rail';
import { parseItchColKey, type ItchColView } from '../../gamestores/itchCollections';
import { parseStoreColKey, type StoreColView } from '../../gamestores/storeCollections';

const state = $state<{
  /** The Library's store row on show, or null for the desktop's rail rows. */
  view: StoreRailKey | null;
  /** itch.io's Collections or one collection on show (TVItchStore README § Collections), instead of `view`. */
  cols: string | null;
  /** Game keys whose cloud saves are syncing now (Sync now). */
  syncing: string[];
  /** Bumped when a drive's GOG games may have changed (a restore, a backup, a removal). */
  driveVersion: number;
}>({
  view: null,
  cols: null,
  syncing: [],
  driveVersion: 0,
});

export const tvStores = {
  get view(): { source: StoreSource; part: StorePart } | null {
    return state.view === null ? null : parseStoreRailKey(state.view);
  },
  get viewKey(): StoreRailKey | null {
    return state.view;
  },
  /** itch.io's Collections (`all`) or one collection on show, else null. */
  get cols(): ItchColView | null {
    return parseItchColKey(state.cols);
  },
  /** Steam's or GOG's Collections (`all`) or one collection (Hidden games too) on show, else null. */
  get storeCols(): StoreColView | null {
    return parseStoreColKey(state.cols);
  },
  get colsKey(): string | null {
    return state.cols;
  },
  syncing(key: string): boolean {
    return state.syncing.includes(key);
  },
  get driveVersion(): number {
    return state.driveVersion;
  },
};

/** Moving onto a store row shows that list. */
export function selectStoreView(source: StoreSource, part: StorePart): void {
  state.view = storeRailKey(source, part);
  state.cols = null;
}

/** Moving onto Collections or a collection (its key) shows it. */
export function selectColsView(key: string): void {
  state.view = null;
  state.cols = key;
}

/** Moving onto any other rail row leaves the store view. */
export function clearStoreView(): void {
  state.view = null;
  state.cols = null;
}

export function setSyncing(key: string, on: boolean): void {
  state.syncing = on ? [...state.syncing.filter((k) => k !== key), key] : state.syncing.filter((k) => k !== key);
}

export function bumpDrives(): void {
  state.driveVersion++;
}

/** Each drive's GOG games as last read (not reactive: a cache). */
export const driveStoreCache = new Map<string, DriveStoreGame[]>();

/** The rail row keys TV mode gives a store row (`r-store:gog:installed`) and a store folder (`fold-store-gog`). */
export function storeRowKey(source: StoreSource, part: StorePart): string {
  return `r-${storeRailKey(source, part)}`;
}
export function storeFoldKey(source: StoreSource): string {
  return `fold-store-${source}`;
}
