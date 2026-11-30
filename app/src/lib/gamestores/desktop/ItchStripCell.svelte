<script lang="ts">
  // One cover in a collection tile's strip (ItchStore prototype `.it-strip i`).
  // A store's own address is fetched through `storeArtSrc` (the CSP refuses
  // web images); the cell stays a plain tile until it answers, or when it fails.
  import { storeArtSrc } from '../storeArt';

  let { cover }: { cover: string } = $props();

  let src = $state<string | null>(null);

  $effect(() => {
    const url = cover;
    let live = true;
    src = null;
    if (url === '') return;
    void storeArtSrc(url).then((s) => {
      if (live) src = s;
    });
    return () => {
      live = false;
    };
  });
</script>

<i class="cell">{#if src}<img {src} alt="" />{/if}</i>

<style>
  .cell {
    display: block;
    min-width: 0;
    background: color-mix(in srgb, var(--line-strong) 60%, var(--field));
    overflow: hidden;
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
