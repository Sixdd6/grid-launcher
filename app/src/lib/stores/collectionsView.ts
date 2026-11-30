// Which collections view a Library shows, told to the stores that load them
// (`collectionsLoad.ts`): itch.io loads the games of the open collection or
// of the overview's tiles, and a store's first list load that still waits
// for the Library's first grid runs at once. Desktop and TV mode call it with
// the rail key on show whenever it changes, and with `null` as they go.
import { colsOnScreen } from './collectionsLoad';
import { setItchColsView } from './itchCollections.svelte';
import { setRommColsView } from './rommCollections.svelte';
import { setStoreColsView } from './storeCollections.svelte';

export function setCollectionsView(key: string | null | undefined): void {
  const v = colsOnScreen(key);
  setItchColsView(v?.store === 'itch' ? (v.kind === 'all' ? { kind: 'all' } : { kind: 'one', id: v.id }) : null);
  setStoreColsView('steam', v?.store === 'steam');
  setStoreColsView('gog', v?.store === 'gog');
  setRommColsView(v?.store === 'romm' ? (v.kind === 'all' ? { kind: 'all' } : { kind: 'one', id: v.id }) : null);
}
