<script lang="ts">
  // One cover in a RomM tile's strip (RommStorefront prototype `.rc-strip i`),
  // desktop and TV. A server cover loads through the image loader
  // (`ensure_image`, with the session's Authorization header); an installed
  // row's cover is a cached file. The cell stays a plain tile while it loads
  // or when it fails.
  import Image from '../Image.svelte';

  let { cover }: { cover: string } = $props();
</script>

<i class="cell"><Image url={cover} alt="" placeholder="" class="cell-img" /></i>

<style>
  .cell {
    display: block;
    min-width: 0;
    background: color-mix(in srgb, var(--line-strong) 60%, var(--field));
    overflow: hidden;
  }

  .cell :global(.cell-img) {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .cell :global(.placeholder.cell-img) {
    padding: 0;
    background: transparent;
  }
</style>
