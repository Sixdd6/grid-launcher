<script lang="ts">
  // itch.io API key (TVItchStore README; prototype `titKeyPage`): the help
  // line, the API key row (A opens the masked on-screen keyboard; a physical
  // keyboard types straight in), and Connect (Start), disabled while empty
  // or while itch.io checks the key. Accepted: back to the itch.io page,
  // connected. Not accepted / no network: a warning note and its card.
  //
  // The key never sits in a Svelte store or `$state`: the keyboard hands it
  // to a plain variable here, which goes once to `itch_login_api_key` and is
  // cleared after a Connect that worked. The row shows dots and the last
  // four characters (designer decision 5).
  import { nav, popPage } from '../nav.svelte';
  import { openKeyboard } from '../overlays/overlays.svelte';
  import type { PageRow } from '../pages/pageRows';
  import { useScreen } from '../screen.svelte';
  import TvButton from '../ui/TvButton.svelte';
  import TvPageRows from '../ui/TvPageRows.svelte';
  import TvStoreMark from './TvStoreMark.svelte';
  import { ITCH_KEY_TV, itchKeyMain, itchKeyNote, itchKeyShown } from './itchWords';
  import { connectItchKey, itchTv } from './itchTv.svelte';

  const myId = nav.topPage?.id;

  /** The typed key: a plain variable, never reactive. */
  let pendingKey = '';
  /** What the row shows: its last four characters and whether one is set. */
  let shown = $state({ tail: '', length: 0 });

  function enterKey(): void {
    void openKeyboard({
      title: ITCH_KEY_TV.keyboard,
      mask: true,
      onDone: (v) => {
        pendingKey = v.trim();
        shown = { tail: pendingKey.slice(-4), length: pendingKey.length };
      },
    });
  }

  async function connect(): Promise<void> {
    if (pendingKey === '' || itchTv.keyBusy) return;
    const ok = await connectItchKey(pendingKey);
    if (!ok) return;
    pendingKey = '';
    shown = { tail: '', length: 0 };
    // Back to the itch.io page, connected (the card is the store-login's).
    if (nav.topPage?.id === myId) await popPage();
  }

  let rows = $derived.by((): PageRow[] => {
    const R: PageRow[] = [
      { kind: 'row', key: 'key', label: ITCH_KEY_TV.row, sub: ITCH_KEY_TV.rowSub, value: itchKeyShown(shown.tail, shown.length), al: 'Type', run: enterKey },
    ];
    const note = itchKeyNote(itchTv.keyBusy, itchTv.keyError);
    if (note) R.push({ kind: 'note', key: 'key-note', text: note.text, warn: note.warn });
    return R;
  });

  let main = $derived(itchKeyMain(itchTv.keyBusy, shown.length > 0));

  useScreen({
    hints: () => (main.disabled ? [] : [{ button: 'MENU', label: 'Connect' }]),
    main: () => ({ disabled: main.disabled, why: main.why, press: () => void connect() }),
  });
</script>

<div class="page" data-scroll="page" data-testid="tv-itch-key">
  <div class="page-in" data-nav="v" id="rows-page">
    <h1 data-testid="tv-rows-title"><TvStoreMark source="itch" lg /> {ITCH_KEY_TV.title}</h1>
    <p class="sub" data-testid="tv-rows-sub">{ITCH_KEY_TV.sub}</p>
    <TvPageRows {rows} />
    <div class="bk-foot">
      <span class="muted"></span>
      <TvButton k="main" primary glyph="MENU" disabled={main.disabled} why={main.why} testId="tv-rows-main" onA={() => void connect()}>{main.label}</TvButton>
    </div>
  </div>
</div>
