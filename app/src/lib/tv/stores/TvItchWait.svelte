<script lang="ts">
  // Finish signing in on this computer's browser (TVItchStore README;
  // prototype `titStart`'s page, designer decision 1): a page, so the
  // controller still reaches Use an API key instead. The browser opened
  // over TV mode; this box waits, with butler's download line while it
  // installs. Cancel (focused) or B stops waiting ("itch.io sign-in
  // cancelled"); a `store-login` closes it (itchTv.svelte.ts). Never "finish
  // in desktop mode", no link to copy, no code to paste.
  import { onDestroy } from 'svelte';
  import { itchWaitToolLine } from '../../gamestores/itch';
  import { gameStores } from '../../stores/gameStores.svelte';
  import { nav } from '../nav.svelte';
  import { useScreen } from '../screen.svelte';
  import TvButton from '../ui/TvButton.svelte';
  import TvStoreMark from './TvStoreMark.svelte';
  import { ITCH_USE_KEY_TV, ITCH_WAIT } from './itchWords';
  import { cancelItchWait, itchTv, itchWaitGone, openItchKeyPage } from './itchTv.svelte';

  const myId = nav.topPage?.id;

  let status = $derived(gameStores.status('itch'));
  let tool = $derived(status ? itchWaitToolLine(status, itchTv.toolWasMissing) : null);

  useScreen({});

  // B pops this page; once it is gone from the pages, GRID stops waiting.
  onDestroy(() => queueMicrotask(() => itchWaitGone(myId)));
</script>

<div class="playing tit-wait" data-testid="tv-itch-wait">
  <div class="box">
    <TvStoreMark source="itch" lg />
    <h1>{ITCH_WAIT.heading}</h1>
    <p>{ITCH_WAIT.body}</p>
    <p class="note">{ITCH_WAIT.note}</p>
    <p class="tit-spin"><span class="sspin"></span> {ITCH_WAIT.spin}</p>
    {#if tool}<p class="note" data-testid="tv-itch-wait-tool">{tool.text}</p>{/if}
    <div class="btns" data-nav="h">
      <TvButton k="tw-key" testId="tv-itch-wait-key" onA={() => void openItchKeyPage()}>{ITCH_USE_KEY_TV}</TvButton>
      <TvButton k="tw-x" al="Cancel" autofocus testId="tv-itch-wait-cancel" onA={() => void cancelItchWait()}>{ITCH_WAIT.cancel}</TvButton>
    </div>
  </div>
</div>
