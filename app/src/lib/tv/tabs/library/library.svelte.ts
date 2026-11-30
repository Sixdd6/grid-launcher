// The Library tab's state that outlives its screen (TvStage remounts a tab on
// every switch): the search and the sort (tvmode.js `S.libQ`, `S.libSort`).
// The selected rail row is the desktop's own (`library/selection.svelte.ts`),
// so both modes agree on it for the session; which folders are closed is the
// one list desktop and TV mode share (`[ui] rail_closed`, uiSettings).
import type { DriveGame } from '../../../api';
import { librarySelection, selectRail } from '../../../library/selection.svelte';
import { driveRailKey, type RailKey } from '../../../library/rail';
import type { LibrarySort } from '../../../library/sort';
import { selEnd } from '../../select.svelte';
import { DEFAULT_DRIVE_SORT, DEFAULT_SORT } from './libraryHeader';
import type { DriveSort } from '../../../library/drive';
import { railRowKey } from './libraryRail';
import { setRailGroupClosed } from '../../../stores/uiSettings.svelte';
import { rememberFocus, showTab } from '../../nav.svelte';
import type { StoreSource } from '../../../api';
import type { StorePart } from '../../../gamestores/rail';
import { clearStoreView, selectColsView, selectStoreView, tvStores } from '../../stores/storeState.svelte';
import { clearRommView, tvRomm } from '../../romm/tvRomm.svelte';

export const lib = $state<{ query: string; sort: LibrarySort; driveSort: DriveSort }>({
  query: '',
  sort: DEFAULT_SORT,
  // A Backup drive's sort, apart from the Library's (ruling E5).
  driveSort: DEFAULT_DRIVE_SORT,
});

/** Moving through the rail selects a row at once; a new row clears the search (item 178). */
export function selectLibRail(key: RailKey): void {
  // Leaving a store view (game stores) or a RomM view for one of the
  // desktop's rows.
  if (tvStores.view !== null || tvStores.colsKey !== null || tvRomm.view !== null) {
    selEnd();
    clearStoreView();
    clearRommView();
    lib.query = '';
  }
  if (librarySelection.key === key) return;
  // Another rail row leaves select mode, as the desktop's does.
  selEnd();
  selectRail(key);
  lib.query = '';
}

/** Each drive's games as last read, so the grid draws at once when the tab
 *  comes back (from Details, another tab). Not reactive: a cache. */
export const driveGamesCache = new Map<string, DriveGame[]>();

/** The Library on a Backup drive: its folder open (and remembered), its row
 *  selected and focused when the tab next shows (items 415, 505; tvmode.js
 *  `showDrive`). */
export function selectDriveRow(key: string): void {
  const rail = driveRailKey(key);
  selectLibRail(rail);
  setRailGroupClosed('drives', false);
  rememberFocus('tab:library', railRowKey(rail));
}

/** Settings › a drive › Show in Library (item 505): pages close, the
 *  Library shows on that drive. */
export function showDriveInLibrary(key: string): void {
  selectDriveRow(key);
  void showTab('library', { again: true });
}

/** Moving onto a store's Installed or Available row (TVStores README §
 *  Library): that list shows at once; a new row clears the search and
 *  leaves select mode. */
export function selectLibStore(source: StoreSource, part: StorePart): void {
  const v = tvStores.view;
  if (v && v.source === source && v.part === part) return;
  selEnd();
  clearRommView();
  selectStoreView(source, part);
  lib.query = '';
}

/** Moving onto itch.io's Collections or a collection (TVItchStore README §
 *  Collections): it shows at once; a new row clears the search and leaves
 *  select mode. */
export function selectLibCols(key: string): void {
  if (tvStores.colsKey === key) return;
  selEnd();
  clearRommView();
  selectColsView(key);
  lib.query = '';
}
