// TV mode's Steam and GOG Collections actions (TVStores README § Collections:
// Steam and GOG): opening a collection from a tile or the "N hidden" chip
// (the list under Collections opens, the row takes the focus and focus goes
// into its grid) and Open Steam / Open GOG.com with its card.
import { tick } from 'svelte';
import { api } from '../../api';
import { openLibraryCard, parseStoreColKey, type ColsSource } from '../../gamestores/storeCollections';
import { setRailGroupClosed } from '../../stores/uiSettings.svelte';
import { storeColsFold } from '../../gamestores/storeCollections';
import { railOpen, scope, setFocus } from '../nav.svelte';
import { selectLibCols } from '../tabs/library/library.svelte';
import { card, fail } from './storeActions';

/** A on a tile or the "N hidden" chip: the collection shows, its row focused, then focus goes into its grid. */
export async function openStoreColTv(key: string): Promise<void> {
  const v = parseStoreColKey(key);
  if (!v) return;
  setRailGroupClosed(v.source, false);
  setRailGroupClosed(storeColsFold(v.source), false);
  selectLibCols(key);
  await tick();
  const row = scope()?.querySelector<HTMLElement>(`[data-k="r-${key}"]`) ?? null;
  if (row) setFocus(row, { instant: true });
  railOpen();
}

/** Open Steam / Open GOG.com: it opens over TV mode, with its card. */
export function openStoreLibraryTv(source: ColsSource): void {
  const c = openLibraryCard(source, 'tv');
  api.storeOpenLibrary(source).then(() => card(c.text, 'success', c.sub), fail);
}
